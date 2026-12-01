#!/usr/bin/env bash
# 文件窗口（egui）性能台架：铺一个合成目录，起私有 Xvfb，在里面点起 `perf_rig_worker`
# （生产开窗那一条 ＋ 合成后端），印每一段的 CPU 毫秒与帧数；再量首帧与一次取那一页。
#   filewin-perf.sh <测试二进制> [项数] [后端二进制]
# 印三组（读数只作取舍线，不进判据、不进门禁）：
#   ① 整趟台架一次：每一段的 CPU 毫秒与帧数（`perf.*`）；
#   ② 首帧：冷（每趟新铺一份目录）· 热（同一份目录再开）各 `ROUNDS` 趟（缺省 5），印每趟的列目录毫秒与首帧毫秒，末行中位；
#   ③ 给了后端二进制 ⇒ 真后端答一次 `files-ls`（照文件窗口那一问：上限 `source::LS_LIMIT`）：回包字节与墙钟，冷一趟 ＋ 热 `ROUNDS` 趟取中位。
# 环境：白名单（PATH · LANG · 临时 HOME / XDG_RUNTIME_DIR）、无会话总线；不碰真家目录。
# 目录与帧日志都铺在那个临时 HOME 底下：测试进程起来时（test-home）把指向 HOME 以外的 `CCM_*` 路径当外漏摘掉。
set -euo pipefail
exe=$1
n=${2:-5000}
be=${3:-}
rounds=${ROUNDS:-5}
repo=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
box=$(mktemp -d "${TMPDIR:-/tmp}/filewin-perf.XXXXXX")
trap 'kill "${xpid:-0}" 2>/dev/null || true; [ -n "${dnum:-}" ] && bash "$repo/tests/scripts/xvfb-free.sh" release "$dnum" "$xpid"; rm -rf "$box"' EXIT
mkdir -p "$box/home" "$box/run"
chmod 700 "$box/run"
# 合成目录 `$1/big`：`n` 个文件（不同扩展名，名字按序号）＋ 几十个子目录
lay() {
  rm -rf "$1"; mkdir -p "$1/big"
  ( cd "$1/big"
    for ((i = 0; i < n; i++)); do
      case $((i % 5)) in 0) e=rs ;; 1) e=ts ;; 2) e=md ;; 3) e=json ;; *) e=log ;; esac
      printf -v f 'f%05d.%s' "$i" "$e"; : > "$f"
    done
    for ((i = 0; i < 40; i++)); do mkdir "d$i"; done )
}
exec 3< <(bash "$repo/tests/scripts/xvfb-free.sh")
xpid=$!
read -r dnum <&3
# rig <目录>：起一趟台架（整趟），印 `perf.*` 那几行。
launch() {
  # exec：后台那一趟的 pid 就是 timeout 本身，收的时候 kill 它、它把信号转给台架
  exec env -i PATH=/usr/bin:/bin LANG=C.UTF-8 HOME="$box/home" XDG_RUNTIME_DIR="$box/run" \
    DISPLAY=":$dnum" CCM_PERF_FILEWIN_DIR="$1" CCM_FILEWIN_FRAME_LOG="$box/home/frames.log" \
    CCM_FILEWIN_XVFB_CHILD=1 \
    timeout 180 "$exe" --ignored --exact workspace::tests::perf_rig_worker --nocapture --test-threads 1
}
rig() {
  rm -f "$box/home/frames.log"
  launch "$1" 2>&1 | grep -E '^perf\.|panicked|FAILED|error' || true
}
# first <目录>：起一趟台架，从起进程到帧日志落下第一帧的墙钟（含起测试进程 · 列目录 · 开窗）；见到第一帧就收。
# 印「列目录毫秒 首帧毫秒」（台架自己那一句 `perf.list.ms` 照抄；60 秒没见到帧 ⇒ 首帧那一格空）。
first() {
  rm -f "$box/home/frames.log" "$box/first.out"
  local t0 ms=""
  t0=$(date +%s%N)
  launch "$1" > "$box/first.out" 2>&1 &
  local pid=$!
  for ((k = 0; k < 6000; k++)); do
    if [ -s "$box/home/frames.log" ]; then ms=$(( ($(date +%s%N) - t0) / 1000000 )); break; fi
    kill -0 "$pid" 2>/dev/null || break
    sleep 0.01
  done
  kill "$pid" 2>/dev/null || true
  wait "$pid" 2>/dev/null || true
  echo "$(sed -n 's/^perf\.list\.ms=//p' "$box/first.out") $ms"
}
median() { sort -n | awk '{a[NR]=$1} END {if (NR) print a[int((NR+1)/2)]; else print "-"}'; }
lay "$box/home/dir"
echo "== 整趟（$n 项）"
rig "$box/home/dir"
[ -n "${KEEP:-}" ] && cp "$box/home/frames.log" "$KEEP" || true
# 首帧：冷 ＝ 每趟新铺一份；热 ＝ 同一份再开
for mode in cold warm; do
  : > "$box/$mode.txt"
  for ((r = 1; r <= rounds; r++)); do
    if [ "$mode" = cold ]; then lay "$box/home/c$r"; d="$box/home/c$r"; else d="$box/home/dir"; fi
    read -r ls_ms ff <<< "$(first "$d")"
    echo "first.$mode.$r list_ms=${ls_ms:--} first_frame_ms=${ff:--}"
    echo "${ls_ms:-} ${ff:-}" >> "$box/$mode.txt"
    [ "$mode" = cold ] && rm -rf "$d"
  done
  echo "first.$mode.median list_ms=$(awk '$1!=""{print $1}' "$box/$mode.txt" | median) first_frame_ms=$(awk '$2!=""{print $2}' "$box/$mode.txt" | median)"
done
# 真后端一次取那一页：files-ls（CLI 那一面，入参从标准输入）
if [ -n "$be" ]; then
  limit=$(sed -n 's/^pub const LS_LIMIT: usize = \([0-9_]*\);/\1/p' "$repo/src/frontend/filewin/src/source.rs" | tr -d _)
  args="{\"path\":\"$box/home/dir/big\",\"limit\":$limit}"
  : > "$box/ls.txt"
  for ((r = 0; r <= rounds; r++)); do
    t0=$(date +%s%N)
    bytes=$(env -i PATH=/usr/bin:/bin LANG=C.UTF-8 HOME="$box/home" XDG_RUNTIME_DIR="$box/run" TZ=UTC \
      "$be" -- --files-ls <<< "$args" | wc -c)
    ms=$(( ($(date +%s%N) - t0) / 1000000 ))
    if [ "$r" = 0 ]; then echo "ls.cold bytes=$bytes ms=$ms"; else echo "ls.warm.$r bytes=$bytes ms=$ms"; echo "$ms" >> "$box/ls.txt"; fi
  done
  # 对照：同一个后端答一条不读目录的 `files-home`，起进程那一截的墙钟
  : > "$box/home.txt"
  for ((r = 1; r <= rounds; r++)); do
    t0=$(date +%s%N)
    env -i PATH=/usr/bin:/bin LANG=C.UTF-8 HOME="$box/home" XDG_RUNTIME_DIR="$box/run" TZ=UTC "$be" -- --files-home <<< '{}' > /dev/null
    echo $(( ($(date +%s%N) - t0) / 1000000 )) >> "$box/home.txt"
  done
  echo "ls.warm.median ms=$(median < "$box/ls.txt")（含起进程）· 对照 files-home ms=$(median < "$box/home.txt")"
fi
