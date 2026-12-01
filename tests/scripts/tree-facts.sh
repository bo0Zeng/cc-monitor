#!/usr/bin/env bash
# 树况：编译机上的树只有送去的源码、没有 `.git`；要问 git 的事只在本机由这一份问一次，写进树根的 `.ccm-tree/`，随源码送过去。
# 用法：root=$(bash tests/scripts/tree-facts.sh) || exit 2      （标准输出是仓根，入口照它 cd）
#   不在开发调度的一趟作业里（没有 `DEVSCHED_JOB`）⇒ 在当前目录所在的 git 顶层问一遍、写好；问不成（不在 git 仓里）⇒ 退 2。
#   在作业里 ⇒ 不问 git：认当前目录往上头一个带 `.ccm-tree/` 的目录；找不到 ⇒ 退 2，说判不了（不退回去问 git）。
# 各份（路径清单 NUL 分隔、仓根相对；整份写进临时目录再换上）：
#   base             起点那一行（base.sh：`<提交> <对着谁>`）；找不到起点 ⇒ 空
#   head             HEAD 一行摘要（`git log --oneline -1`；还没有提交 ⇒ 空，下同）
#   changes          相对起点改到的：`状态\t路径[\t新路径]` 一行一条（工作树对起点 `diff --name-status -M`），没跟踪的记 `A\t路径`；找不到起点 ⇒ 空
#   files            跟踪的 ＋ 没跟踪又没忽略的（`ls-files --cached --others --exclude-standard`）
#   stage            索引（`ls-files -s`：`<模式> <对象> <级>\t<路径>`）
#   head-tree        HEAD 的树（`ls-tree -r`：`<模式> <类> <对象>\t<路径>`）
#   gitignore-dirty  没跟踪或改过没提交的 `.gitignore`（`status --porcelain`，一行一条；干净 ⇒ 空）
#   branch           当前分支（`symbolic-ref --short HEAD`）；分离的 HEAD ⇒ 空
#   merge-tree       当前分支就是下面 `merge_branch` 登的合并分支 ⇒ 它的名字一行，否则空。合并分支的名字只登在这里；
#                    「这棵是不是合并树」只照这一份认（重打生成物 `generated-drift.sh --write` 照它拦），作业里读随源码送去的这一份
#   fork/            分叉点（HEAD 与 main，没有就 origin/main）那一份：base（提交；找不到 ⇒ 空，why 写为什么）· tree（那时的文件名单）·
#                    old/<对象号> ＋ old-index（`<对象号>\t<路径>`：分叉点以来改过 · 删掉的文件在那时的原文；按对象号存，不带源码后缀）·
#                    log · diff-head · diff-base（三份改名记录，`--name-status -z`）
#   `.ccm-tree/` 自己不进任何一份。读的：quick-check.sh · gate-affected/plan.py · worktree-ro.sh · generated-drift.sh ·
#   exec-bit-guard.sh · worktree-clean.py · guard-core（文件清单 · 基线）。
# 问 git 的任一步退非 0（连接在管道里的那几步也算：pipefail）⇒ 不换上新的一份、退 2（漏了文件的树况会让快检少跑）。
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
name=.ccm-tree
# 合并树的分支（生成物 · 金样只在它上面重打）：名字只登这一处，换了合并分支改这一行
merge_branch=w8/arch
if [ -n "${DEVSCHED_JOB:-}" ]; then
  d=$PWD
  while :; do
    [ -d "$d/$name" ] && { echo "$d"; exit 0; }
    [ "$d" = / ] && break
    d=$(dirname "$d")
  done
  echo "tree-facts: 作业里找不到本机算好的树况（$PWD 往上没有 $name/）—— 判不了：快检 · 门禁直接敲，别套 devsched --" >&2
  exit 2
fi
root=$(git rev-parse --show-toplevel 2>/dev/null) || { echo "tree-facts: 不在 git 仓里 —— 算不了树况" >&2; exit 2; }
cd "$root" || exit 2
new=$(mktemp -d "$root/$name.new.XXXXXX") || exit 2
trap 'rm -rf "$new"' EXIT
not_me=":(exclude)$name" not_tmp=":(exclude)$name.new.*"
g() { git -c core.quotepath=false "$@"; }
# 分叉点那一份（`fork/`，「只许变短」的名单对着它判，guard-core 的 baseline_text 读）：HEAD 与 main（没有就 origin/main）的分叉点。
#   找不到 ⇒ base 空、why 写为什么（判据照它报红）。改名识别不设上限（多了 git 会悄悄不认改名）。
fork_facts() {
  local fk=$1 r ref= fork p
  mkdir -p "$fk/old" || return 1
  for r in main origin/main; do g rev-parse --verify -q "$r^{commit}" >/dev/null && { ref=$r; break; }; done
  if [ -z "$ref" ]; then
    : > "$fk/base"; echo "$root 里 main · origin/main 都不在（CI 的检出要 fetch-depth: 0）" > "$fk/why"; return 0
  fi
  if ! fork=$(g merge-base HEAD "$ref" 2>/dev/null) || [ -z "$fork" ]; then
    : > "$fk/base"; echo "HEAD 与 $ref 找不到分叉点（浅克隆把历史截掉了？）" > "$fk/why"; return 0
  fi
  echo "$fork" > "$fk/base" &&
  g ls-tree -r -z --name-only "$fork" > "$fk/tree" &&
  g -c diff.renameLimit=0 log --reverse --topo-order --format= --find-renames --name-status -z "$fork..HEAD" > "$fk/log" &&
  g -c diff.renameLimit=0 diff --find-renames --name-status -z HEAD > "$fk/diff-head" &&
  g -c diff.renameLimit=0 diff --find-renames --name-status -z "$fork" > "$fk/diff-base" || return 1
  # 分叉点以来（连工作树里没提交的）改过 · 删掉的文件：分叉点那一版的原文按对象号存 old/<对象号>（不带后缀：走文件系统的判据不会当它是源码），
  #   old-index 一条 `<对象号>\t<路径>`（NUL 分隔）；没改过的就是工作树里那一份
  local id
  : > "$fk/old-index" || return 1
  while IFS= read -r -d '' p; do
    id=$(g rev-parse -q --verify "$fork:$p" 2>/dev/null) || continue
    g cat-file blob "$id" > "$fk/old/$id" && printf '%s\t%s\0' "$id" "$p" >> "$fk/old-index" || return 1
  done < <(g diff --no-renames --name-only -z "$fork")
}
{
  bash "$here/base.sh" > "$new/base" || : > "$new/base"
  # 还没有提交的仓（判据的夹具）：head · head-tree 为空
  if g rev-parse -q --verify HEAD >/dev/null; then
    g log --oneline -1 > "$new/head" && g ls-tree -r -z HEAD > "$new/head-tree"
  else
    : > "$new/head"; : > "$new/head-tree"
  fi &&
  if [ -s "$new/base" ]; then
    read -r b _ < "$new/base"
    { g diff --name-status -M "$b" -- . "$not_me" "$not_tmp" &&
      g ls-files --others --exclude-standard -- . "$not_me" "$not_tmp" | sed 's/^/A\t/'; } > "$new/changes"
  else
    : > "$new/changes"
  fi &&
  g ls-files -z --cached --others --exclude-standard -- . "$not_me" "$not_tmp" > "$new/files" &&
  g ls-files -z -s > "$new/stage" &&
  g status --porcelain -- ':(glob)**/.gitignore' > "$new/gitignore-dirty" &&
  { branch=$(g symbolic-ref -q --short HEAD) || branch=; [ -z "$branch" ] || printf '%s\n' "$branch"; } > "$new/branch" &&
  if [ -n "$branch" ] && [ "$branch" = "$merge_branch" ]; then
    printf '%s\n' "$branch" > "$new/merge-tree"
  else
    : > "$new/merge-tree"
  fi &&
  fork_facts "$new/fork"
} || { echo "tree-facts: 问 git 没问成 —— 算不了树况" >&2; exit 2; }
rm -rf "${root:?}/$name" && mv "$new" "$root/$name" || exit 2
trap - EXIT
echo "$root"
