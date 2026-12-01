#!/usr/bin/env bash
# 重打金样的唯一入口。金样判据只比不写：现打的与仓里那份不一样时，现打的那份落在本树 `.build/golden/<仓相对路径>`、判据红
#   （`tests/backend/golden.rs`）。对过那几份之后跑本脚本，逐份拷回仓里原处、删掉现打的那份；下一趟测试照常比。
# 用法：bash tests/scripts/bless-golden.sh                 退 0 = 拷回了（逐份印出）；1 = 没有现打的金样。
#       bash tests/scripts/bless-golden.sh --newer <文件>  只拷比那份文件新的（重打生成物 `generated-drift.sh --write` 只拷它那一趟落下的，
#                                                          之前别的判据落下、人还没对过的不碰）；一份都没有也退 0。
set -euo pipefail
# 仓根：从当前目录往上头一个带 `.git` 或树况 `.ccm-tree/` 的目录（编译机上没有 .git，不问 git）
root=$PWD
until [ -e "$root/.git" ] || [ -d "$root/.ccm-tree" ]; do
  [ "$root" = / ] && { echo "bless-golden: $PWD 往上找不到仓根（.git 或 .ccm-tree）"; exit 2; }
  root=$(dirname "$root")
done
fresh="$root/.build/golden"
newer=()
if [ "${1:-}" = "--newer" ]; then
  [ -e "${2:-}" ] || { echo "bless-golden: --newer 后面要一份在的文件"; exit 2; }
  newer=(-newer "$2")
fi
n=0
if [ -d "$fresh" ]; then
  while IFS= read -r -d '' f; do
    rel=${f#"$fresh"/}
    mkdir -p -- "$(dirname -- "$root/$rel")"
    cp -- "$f" "$root/$rel"
    rm -- "$f"
    echo "重打 $rel"
    n=$((n + 1))
  done < <(find "$fresh" -type f ${newer[@]+"${newer[@]}"} -print0)
  find "$fresh" -depth -type d -empty -delete
fi
[ "$n" -gt 0 ] || [ ${#newer[@]} -gt 0 ] || { echo "bless-golden: $fresh 下没有现打的金样（先跑红了的那几条判据）"; exit 1; }
