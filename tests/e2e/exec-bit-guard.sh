#!/bin/bash
# 结构性守卫：带 shebang 的脚本在 **git 里**必须记成 100755。
#
# 为什么需要这条：本仓 `core.fileMode=false`（`git config core.fileMode`），
# git **忽略文件系统的可执行位**——所以文件在盘上是 755、`git add` 之后仍被记成 100644，
# 而且本地怎么跑都正常（本地用的是盘上那份），**只有干净 checkout 才会暴露**。
# 已经踩过两次：
#   ① R00：`src/shared/ccm` 记成 644 → CI 上 `-bash: …/shared/ccm: Permission denied`，
#      e2e 连红三轮才靠 pane dump 定位到；
#   ② B01：13 个 cc-bus 脚本 `git add` 后全部是 100644。
# 靠"记得 git update-index --chmod=+x"是纪律，这条脚本把它变成门禁。
#
# **本脚本自身的失效模式**（B01 审计实测复现，逐条修在下面）：沉默即通过。
# 早期版本既不校验 `git ls-files` 的退出码、也不校验受检文件数，于是
# `src/shared/` 一旦改名/移动，或 git 在 CI 容器里因任何原因失败（如 dubious ownership），
# 它就**恒绿并且理直气壮地打印"全部 100755"**——那才是"守卫变摆设"的真实入口，
# 而不是当初担心的 `core.fileMode`（那条已实测排除：`ls-files -s` 报的是 index 里
# 已记录的模式，不受 fileMode 影响；CI 全新 clone 的 index 由 tree 生成，正是要断言的东西）。
set -o pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$HERE/../.." && pwd)"
cd "$REPO" || exit 1

# `tests/e2e/` 下**约 20 个**带 shebang 的 .sh 是 100644 且**故意的**——它们一律经 `bash "$X"`
# 调用（见 tests/e2e/resume-suite.sh:52、tests/e2e/graylight-suite.sh:63），不依赖自身可执行位。
# 所以这里**不能**把 glob 放宽到 `tests/e2e/`（会误伤那 20 个），而是显式白名单：
# 下面两个是**被直接执行**的，与 src/shared/** 属同一失效类（退回 644 → 本地看不出、CI 才炸）。
ALLOWLIST=(
  tests/e2e/fake-claude          # 作为 launcher 路径喂进 tmux 命令串与 backendPath，被直接 exec
  tests/e2e/backend-wrapper.sh    # 作为 backendPath 由 app 直接执行
)

fail=0
checked=0
# **按作用域分开计数**：只统计总数不够——白名单那 2 个恒在，会把"src/shared/ 整个消失"
# 这一变异盖成绿的（实测：`git rm -r --cached shared` 后总数仍为 2 → 旧自检不触发）。
# 每个作用域必须各自证明"我确实查到了东西"。
checked_shared=0

# 取 git **index** 里记录的模式（不是盘上的）：读树况的 `stage`（tests/scripts/tree-facts.sh 在本机照索引写好；
#   编译机上的树没有 .git，不问 git）。树况调不成 ⇒ 判不了，退 2。
facts_root="$(bash "$REPO/tests/scripts/tree-facts.sh")" || { echo "守卫判不了：没有树况（tests/scripts/tree-facts.sh）"; exit 2; }
stage="$facts_root/.ccm-tree/stage"
git_mode() {
  local rec
  while IFS= read -r -d '' rec; do
    [ "${rec#*$'\t'}" = "$1" ] && { printf '%s\n' "${rec%% *}"; return; }
  done < "$stage"
}

check_one() {
  local f="$1" mode
  mode="$(git_mode "$f")"
  # symlink（120000）：`git update-index --chmod=+x` 对它无意义，报也没有可行修法 → 跳过并说明。
  # （审计 S1：目前 src/shared/ 无 symlink，属潜伏；宁可显式跳过，也不给出一条无效的修复建议。）
  if [ "$mode" = "120000" ]; then
    printf 'SKIP | %s 是符号链接（git 120000），可执行位由目标决定\n' "$f"
    return 0
  fi
  checked=$((checked+1))
  if [ "$mode" != "100755" ]; then
    printf 'FAIL | %s 带 shebang 但 git 里是 %s（应为 100755）\n' "$f" "$mode"
    printf '       修法: git update-index --chmod=+x %s\n' "$f"
    fail=$((fail+1))
  else
    printf 'PASS | %s = 100755\n' "$f"
  fi
}

# 用 -z：`git ls-files` 默认 `core.quotePath=true`，**非 ASCII 文件名会被输出成 C 转义**
# （如 "shared/probe/\350\204\232..."），于是 `head -c 2 "$f"` 找不到文件而被静默跳过。
# 仓可能住在非 ASCII 的目录里、文档全中文——这不是理论风险（实测复现过）。
# 同时把 git 的退出码落地：早期版本用进程替换 `< <(git ls-files …)`，git 失败也拿不到 rc。
list="$(mktemp)" || exit 1
trap 'rm -f "$list"' EXIT
if ! { while IFS= read -r -d '' rec; do
         p=${rec#*$'\t'}; case "$p" in src/shared/*) printf '%s\0' "$p" ;; esac
       done < "$stage"; } > "$list"; then
  echo "守卫自检失败：读树况的索引失败 —— 不能把它当成'没有文件要查'"
  exit 1
fi

while IFS= read -r -d '' f; do
  # 模式取自索引；shebang 读工作树那一份（编译机上没有索引里的内容）。跟踪着却不在工作树里的 ⇒ 说出来、不静默跳过。
  # 只看有 shebang 的：examples/*.service、SKILL.md、*.md 这些不该可执行。
  # 判 shebang 走**内容比较**：读文件头两个字节，不经管道（不会因 SIGPIPE 叠 pipefail 被当成「没有 shebang」）。
  if [ ! -e "$f" ] && [ ! -L "$f" ]; then
    printf 'SKIP | %s 跟踪着、工作树里没有（判不了它的 shebang）\n' "$f"
    continue
  fi
  first2="$(head -c 2 < "$f" 2>/dev/null)" || true
  [ "$first2" = '#!' ] || continue
  check_one "$f"
  checked_shared=$((checked_shared+1))
done < "$list"

for f in "${ALLOWLIST[@]}"; do
  if [ -z "$(git_mode "$f")" ]; then
    printf 'FAIL | 白名单条目 %s 不在 git 里（改名了？请同步更新本脚本的 ALLOWLIST）\n' "$f"
    fail=$((fail+1))
    continue
  fi
  check_one "$f"
done

echo
# **自检**：受检数为 0 说明这条守卫已经失去意义（shared/ 改名/移动、glob 写错、
# git 只是"成功地返回了 0 行"）。此时必须红，不能打印"全部 100755"（审计 I1）。
if [ "$checked" -eq 0 ]; then
  echo "===== 守卫自检失败：0 个受检文件 —— 这条守卫已形同虚设 ====="
  exit 1
fi
if [ "$checked_shared" -eq 0 ]; then
  echo "===== 守卫自检失败：src/shared/ 下 0 个带 shebang 的受检文件 —— 该目录改名/移动了？ ====="
  echo "      （白名单条目仍在，故总数非 0；但 src/shared/** 这个主作用域已失守）"
  exit 1
fi
if [ "$fail" -gt 0 ]; then
  echo "===== 合计 FAIL=$fail（受检 $checked）—— 干净 checkout 上这些文件将不可执行 ====="
  exit 1
fi
echo "===== 合计 PASS（受检 $checked），带 shebang 的文件在 git 里均为 100755 ====="

# ---------------------------------------------------------------------------
# 漂移软警告（非阻断）：
# 上游缺席 → no-op；有差异 → 警告但**不改退出码**。
#
# 为什么现在就要：仓内 `src/shared/bus/` 今天是**死副本**（无 include_str!、无部署代码
# 引用它），漂移不会让任何东西变红——但盘上那份是**活的**（~/.local/bin 12 条软链指着它，
# 本机此刻就有 cc-bus 实例在跑），且这份代码的历史正是"一直手改、无版本管理"。
# 真正会被咬到的不是仓库，是 **B02**：其 §2.1/§2.4 是一张**按行号写死**的对拍表，
# 用来论证"删掉预信任那 46 行不是回归"。若两份之间发生了手改，B02 就是在对着一个
# **已经不是运行态**的基线做等价性证明。故这条警告保护的是那份论证，不是文件本身。
#
# 刻意**不**把盘上那份改成指向仓内工作树的 symlink：`git checkout` 到别的分支/旧 commit
# 会当场把用户正在运行的消息总线换掉——那比漂移糟得多。
UPSTREAM="$HOME/.claude/skills/cc-bus"
if [ -d "$UPSTREAM" ] && [ -d src/shared/bus ]; then
  if ! diff -r -q --exclude='*.bak*' "$UPSTREAM" src/shared/bus > /dev/null 2>&1; then
    echo
    echo "警告（不阻断）：src/shared/bus 与 $UPSTREAM 已漂移。"
    echo "  差异： diff -r --exclude='*.bak*' \"$UPSTREAM\" src/shared/bus"
    echo "  影响： B02 的等价性论证按行号锚定在仓内这份基线上，漂移会使其失效。"
  fi
fi
