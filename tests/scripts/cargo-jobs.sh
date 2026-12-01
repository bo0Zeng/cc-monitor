#!/usr/bin/env bash
# cargo 的并行数（`CARGO_BUILD_JOBS`）只在这一处算：外面设了照它；没设 ⇒ 4 与本进程可用核数取小。
#   核数照 `nproc`（认亲和：调度收窄了这一趟能用的核，就照收窄后的算）。几十棵树同时编时，一路多给 job 只是多占内存、抢别人的时间片。
# 用法：jobs=$(bash tests/scripts/cargo-jobs.sh)   （快检 · 打号 · 门禁入口都照它）
set -u
if [ -n "${CARGO_BUILD_JOBS:-}" ]; then echo "$CARGO_BUILD_JOBS"; exit 0; fi
n=$(nproc 2>/dev/null) || n=1
[ "$n" -ge 1 ] 2>/dev/null || n=1
echo $(( n < 4 ? n : 4 ))
