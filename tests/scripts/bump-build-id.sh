#!/usr/bin/env bash
# 发版时打版本号的机械那一半：改 `src/backend/common/id.rs` 的 `BUILD_ID`；子命令集变了就改指纹历史表
#   （`tests/backend/build_id_guard.rs` 的 `SUBCOMMAND_HISTORY` 只留「上一版 ＋ 当前版」两行 ⇒ 删最老那行、追加新行）。
# 用法：在仓里任一处 `bash tests/scripts/bump-build-id.sh <新 id>`（新 id 照 `p<代号><一个小写字母>-<名>`，代号可多位数，与部署判新旧的序键 `deploy_contract::build_order` 同一口径）。
# 新行从哪来：指纹那条红时印一行 `NEW-ROW: ("<新 id>", "<指纹>")`，本脚本按它改表 —— 指纹只有那条测试会算，这里不另算一份。
# 不做的：re-embed（下一步，`tests/scripts/re-embed.sh`）。
# 测试在沙箱里跑：HOME 与 TMUX_TMPDIR 指到 `.build/` 下的一次性目录，清掉 TMUX / TMUX_PANE。
# 两趟 cargo test 都跑在根包与 backend-control 上（hx2 那条编在 backend-control，默认成员只有根包）；每个过滤词各至少一行
#   `test … ok` 才算跑过（`test result: ok. 0 passed` 是一条都没跑到，不算过）。
# 判据：`build_id_guard::tests::the_bump_script_walks_both_paths`（假 cargo，没变 / 变了两条路各走一次 · 过滤词没跑到 ⇒ 红）。
# 末行 `BUMP: OK` / `BUMP: 红 —— <为什么>`。
set -uo pipefail
new=${1:-}
[ -n "$new" ] || { echo "BUMP: 红 —— 用法：bump-build-id.sh <新 id>"; exit 2; }
root=$(git rev-parse --show-toplevel) || exit 2
cd "$root" || exit 2
lib=src/backend/common/id.rs
guard=tests/backend/build_id_guard.rs
[[ $new =~ ^p[0-9]+[a-z]-[a-z0-9-]+$ ]] || { echo "BUMP: 红 —— $new 不是 p<代号><小写字母>-<名> 的形状"; exit 1; }
old=$(sed -n 's/^pub const BUILD_ID: &str = "\([^"]*\)";$/\1/p' "$lib")
[ -n "$old" ] || { echo "BUMP: 红 —— $lib 里抠不出 BUILD_ID"; exit 1; }
[ "$old" != "$new" ] || { echo "BUMP: 红 —— 新旧 id 一样（$old）"; exit 1; }
mkdir -p .build
box=$(mktemp -d "$root/.build/bump-box.XXXXXX") || exit 2
trap 'rm -rf "$box"' EXIT
mkdir -p "$box/home" "$box/tmux"
cargo_home=${CARGO_HOME:-$HOME/.cargo}
rustup_home=${RUSTUP_HOME:-$HOME/.rustup}
t() { (cd src/backend && env -u TMUX -u TMUX_PANE HOME="$box/home" TMUX_TMPDIR="$box/tmux" CARGO_HOME="$cargo_home" \
  RUSTUP_HOME="$rustup_home" CARGO_BUILD_JOBS="$(bash "$root/tests/scripts/cargo-jobs.sh")" nice -n 10 cargo test --lib -p cc-monitor-backend -p backend-control -- "$@" 2>&1); }
# missed <输出> <过滤词…>：印头一个一行 `test … ok` 都没有的过滤词、退 1（都有 ⇒ 不印、退 0）。
missed() { local out=$1 w; shift; for w in "$@"; do
  printf '%s\n' "$out" | grep -E '^test .* \.\.\. ok$' | grep -F -- "$w" >/dev/null || { echo "$w"; return 1; }; done; }
sed -i "s/^pub const BUILD_ID: &str = \"$old\";\$/pub const BUILD_ID: \&str = \"$new\";/" "$lib"
echo "  BUILD_ID $old → $new"
out=$(t build_id_guard::tests::adding_a_subcommand_forces_a_build_id_bump)
row=$(printf '%s\n' "$out" | sed -n 's/^ *NEW-ROW: (\\\{0,1\}"<新 id>\\\{0,1\}", \(".*"\))$/\1/p' | head -1)
if [ -z "$row" ]; then
  printf '%s\n' "$out" | grep -q 'test result: ok' || { printf '%s\n' "$out" | tail -15; echo "BUMP: 红 —— 指纹那条没过，也没印 NEW-ROW"; exit 1; }
  miss=$(missed "$out" build_id_guard::tests::adding_a_subcommand_forces_a_build_id_bump) \
    || { echo "BUMP: 红 —— 过滤词 $miss 一条都没跑到（历史表没动）"; exit 1; }
  echo "  子命令集没变 ⇒ 历史表不动"
else
  python3 - "$guard" "$new" "$row" <<'PY' || { echo "BUMP: 红 —— 改表失败"; exit 1; }
import re, sys
p, new, row = sys.argv[1:]
s = open(p, encoding="utf-8").read()
m = re.search(r"(    const SUBCOMMAND_HISTORY: &\[\(&str, &str\)\] = &\[\n)(.*?)(\n    \];)", s, re.S)
if not m:
    sys.exit("找不到 SUBCOMMAND_HISTORY")
rows = re.findall(r'        \(\n            "[^"\n]+",\n            "[^\n]*",\n        \),', m.group(2))
if len(rows) != 2:
    sys.exit(f"表里不是两行：{len(rows)}")
body = rows[1] + "\n" + f'        (\n            "{new}",\n            {row},\n        ),'
open(p, "w", encoding="utf-8").write(s[: m.start(2)] + body + s[m.end(2):])
PY
  echo "  子命令集变了 ⇒ 历史表删最老那行、追加 $new"
fi
out=$(t build_id_guard hx2_every)
if printf '%s\n' "$out" | grep -q 'test result: FAILED' || ! printf '%s\n' "$out" | grep -q 'test result: ok'; then
  printf '%s\n' "$out" | grep -E 'panicked|FAILED' | head; echo "BUMP: 红 —— 改完 build_id_guard / hx2 没绿"; exit 1
fi
miss=$(missed "$out" build_id_guard hx2_every) || { echo "BUMP: 红 —— 过滤词 $miss 一条都没跑到"; exit 1; }
echo "  build_id_guard ＋ hx2 绿；接着 re-embed"
echo "BUMP: OK"
