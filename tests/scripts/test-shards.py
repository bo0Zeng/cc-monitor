#!/usr/bin/env python3
"""测试按历史耗时切段：切法只这一份，开发调度不认识它；表的路径由调用方给（快检 quick-check.sh · worktree-ro.sh）。

用法：
  python3 test-shards.py cargo <树的目录> <耗时表> [-- <给测试程序的参数…>]
      cargo 那两段（backend · shell）先编后分、在同一台上分：先 `cargo test --workspace --lib --no-fail-fast --no-run` 编一回，
      拿到各测试程序；耗时表（一行 `<程序名>\t<秒>`，这一台这一棵树上一回的）量得到 ⇒ 照它把程序分进 N 组、各组并起、
      组内一个接一个直接起程序，每个程序的输出照 cargo 的样子（`Running … (<程序>)` 起头）整块印出；
      量不到 ⇒ 一组：照旧 `cargo test --workspace --lib --no-fail-fast -- <参数>`。跑完把这一回各程序的秒数写回耗时表。
      退出码：编不过 ⇒ cargo 的码；有程序红 ⇒ 101（同 cargo）；全绿 ⇒ 0。
  python3 test-shards.py plan <耗时表> <程序名…>
      只印分组（一组一行，程序名空格分隔）；量不到 ⇒ 一行列全部。判据与排查用。
  python3 test-shards.py segs <整趟记录目录> <段名>
      跨台切几段：读近 5 份整趟记录（`<日期>-<时刻>.log`）里那一段各片的 `[<段名>(-<i>)]   墙钟 <秒>s` 合计，取中位，
      印 N ＝ min(4, ⌈中位 ÷ 300⌉)；一份都读不到 ⇒ 1。
程序名 ＝ 测试程序文件名去掉末尾 `-<哈希>`（同快检逐条耗时表里的「测试程序」那一列）。
"""
import concurrent.futures
import json
import math
import os
import re
import shutil
import signal
import statistics
import subprocess
import sys
import threading
import time

MAX_GROUPS = 4  # 并起的组数上限：段的申请是 8 核，测试多在等 tmux · 定时器，4 组并起不挤
MAX_SEGS = 4  # vitest 跨台至多切几段
SEG_TARGET = 300  # 跨台切段时一段的目标秒数
SEG_LOGS = 5  # 读近几份整趟记录
CARGO_TEST = ["cargo", "test", "--workspace", "--lib", "--no-fail-fast"]


def stem(path):
    """测试程序文件名去掉末尾 `-<哈希>`。"""
    return re.sub(r"-[0-9a-f]+$", "", os.path.basename(path))


def read_table(path):
    """耗时表 → {程序名: 秒}；没有 · 读不成 ⇒ {}。"""
    times = {}
    try:
        with open(path, encoding="utf-8") as f:
            for line in f:
                parts = line.rstrip("\n").split("\t")
                if len(parts) != 2:
                    continue
                try:
                    secs = float(parts[1])
                except ValueError:
                    continue
                if secs >= 0:
                    times[parts[0]] = secs
    except OSError:
        return {}
    return times


def write_table(path, times):
    if not times:
        return
    os.makedirs(os.path.dirname(path) or ".", exist_ok=True)
    tmp = f"{path}.{os.getpid()}.part"
    with open(tmp, "w", encoding="utf-8") as f:
        for name, secs in sorted(times.items(), key=lambda kv: (-kv[1], kv[0])):
            f.write(f"{name}\t{secs:.2f}\n")
    os.replace(tmp, path)


def plan(times, names):
    """把 names 分组：量不到（names 里一个都不在表里）⇒ None；不然按耗时从大到小、每次放进眼下最轻的那组（LPT）。
    表里没有的程序按已知的中位数算。组数 N ＝ min(MAX_GROUPS, 程序数, ⌈合计 ÷ 最长⌉)。"""
    known = [times[n] for n in names if n in times]
    if not known:
        return None
    mid = statistics.median(known)
    weight = {n: times.get(n, mid) for n in names}
    total = sum(weight.values())
    longest = max(weight.values())
    n = 1 if longest <= 0 else min(MAX_GROUPS, len(names), max(1, math.ceil(total / longest)))
    groups = [[] for _ in range(n)]
    load = [0.0] * n
    for name in sorted(names, key=lambda x: (-weight[x], x)):
        i = load.index(min(load))
        groups[i].append(name)
        load[i] += weight[name]
    return [g for g in groups if g]


def compile_tests(cwd):
    """编一回，回 [(程序路径, 清单路径, 包名, 源文件)]；编不过 ⇒ (cargo 的码, None)。诊断照 cargo 的样子进标准错误。"""
    p = subprocess.Popen(CARGO_TEST + ["--no-run", "--message-format=json-render-diagnostics"],
                         cwd=cwd, stdout=subprocess.PIPE, text=True, errors="replace")
    bins = []
    for line in p.stdout:
        if not line.startswith("{"):
            continue
        try:
            msg = json.loads(line)
        except ValueError:
            continue
        if msg.get("reason") != "compiler-artifact" or not msg.get("executable"):
            continue
        if not (msg.get("profile") or {}).get("test"):
            continue
        target = msg.get("target") or {}
        bins.append((msg["executable"], msg.get("manifest_path", ""), package_name(msg.get("package_id", ""), msg.get("manifest_path", "")),
                     target.get("src_path", "")))
    rc = p.wait()
    return rc, (bins if rc == 0 else None)


def package_name(pid, manifest):
    """包名：老写法 `名 版本 (来源)`；新写法 `来源#名@版本`，名与目录同名时只写 `来源#版本`。"""
    m = re.match(r"^(\S+) \S+ \(", pid)
    if m:
        return m.group(1)
    m = re.search(r"#([^@#]+)@[^@#]*$", pid)
    if m:
        return m.group(1)
    return os.path.basename(os.path.dirname(manifest)) or "?"


def runner_prefix():
    """外面给测试程序设的 runner：同 cargo，只认本机目标三元组那一个 `CARGO_TARGET_<三元组>_RUNNER`（三元组照 `rustc -vV` 的 host）。"""
    try:
        vv = subprocess.run(["rustc", "-vV"], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True).stdout
    except OSError:
        return []
    m = re.search(r"^host: (\S+)$", vv, re.M)
    if not m:
        return []
    return os.environ.get("CARGO_TARGET_" + m.group(1).upper().replace("-", "_") + "_RUNNER", "").split()


def usable_cpus():
    """这一进程能用的核：CPU 亲和的核数；这一进程所在的 cgroup（一路往上）有 CPU 配额 ⇒ 再同 ⌈配额 ÷ 周期⌉ 取小。至少 1。"""
    try:
        n = len(os.sched_getaffinity(0))
    except (AttributeError, OSError):
        n = os.cpu_count() or 1
    try:
        with open("/proc/self/cgroup", encoding="utf-8") as f:
            rel = next((line.split("::", 1)[1].strip() for line in f if line.startswith("0::")), None)
    except OSError:
        rel = None
    while rel is not None:
        try:
            with open(os.path.join("/sys/fs/cgroup", rel.lstrip("/"), "cpu.max"), encoding="utf-8") as f:
                quota, period = f.read().split()[:2]
            if quota != "max":
                n = min(n, max(1, math.ceil(int(quota) / int(period))))
        except (OSError, ValueError):
            pass
        if rel in ("", "/"):
            break
        rel = os.path.dirname(rel.rstrip("/"))
    return max(1, n)


SIGNAMES = {getattr(signal, n): n for n in dir(signal) if n.startswith("SIG") and not n.startswith("SIG_")}


def run_groups(cwd, bins, groups, args):
    """各组并起、组内一个接一个；回 ({程序名: 秒}, [红的包])。"""
    by_name = {}
    for b in bins:
        by_name.setdefault(stem(b[0]), []).append(b)
    pre = runner_prefix()
    cargo = os.environ.get("CARGO") or shutil.which("cargo") or "cargo"
    # 几组并起，每个程序的测试线程照组数分（外面给的 RUST_TEST_THREADS，没给照这一进程能用的核），合起来不比一回 cargo test 多
    try:
        total_threads = int(os.environ.get("RUST_TEST_THREADS", "")) or usable_cpus()
    except ValueError:
        total_threads = usable_cpus()
    threads = str(max(1, total_threads // len(groups)))
    out_lock = threading.Lock()
    times, red = {}, []

    def one(exe, manifest, pkg, src):
        pkg_dir = os.path.dirname(manifest) or cwd
        env = dict(os.environ, CARGO=cargo, CARGO_MANIFEST_DIR=pkg_dir, CARGO_MANIFEST_PATH=manifest, CARGO_PKG_NAME=pkg,
                   RUST_TEST_THREADS=threads)
        env["LD_LIBRARY_PATH"] = os.pathsep.join(x for x in [os.path.dirname(exe), os.environ.get("LD_LIBRARY_PATH", "")] if x)
        t0 = time.monotonic()
        p = subprocess.run(pre + [exe] + args, cwd=pkg_dir, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                           stdin=subprocess.DEVNULL)
        secs = time.monotonic() - t0
        rel_src = os.path.relpath(src, pkg_dir) if src else "src/lib.rs"
        text = p.stdout.decode("utf-8", "replace")
        lines = [f"     Running unittests {rel_src} ({os.path.relpath(exe, cwd)})", text.rstrip("\n"), ""]
        if p.returncode != 0:
            lines.append(f"error: test failed, to rerun pass `-p {pkg} --lib`")
            if p.returncode < 0:
                sig = -p.returncode
                lines += ["", "Caused by:",
                          f"  process didn't exit successfully: `{' '.join([exe] + args)}` (signal: {sig}, {SIGNAMES.get(sig, 'SIG?')})"]
        with out_lock:
            print("\n".join(lines), flush=True)
            times[stem(exe)] = secs
            if p.returncode != 0:
                red.append(pkg)

    def group(names):
        for name in names:
            for b in by_name.get(name, []):
                one(*b)

    with concurrent.futures.ThreadPoolExecutor(max_workers=len(groups)) as pool:
        for f in [pool.submit(group, g) for g in groups]:
            f.result()
    return times, red


def run_plain(cwd, args):
    """一组：照旧交给 cargo test，输出原样过、顺手记下各程序的秒数（`Running … (<程序>)` 之后那一行 `finished in <秒>s`）。"""
    p = subprocess.Popen(CARGO_TEST + ["--"] + args, cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                         text=True, errors="replace")
    times, cur = {}, None
    for line in p.stdout:
        sys.stdout.write(line)
        sys.stdout.flush()
        m = re.match(r"^\s*Running .*\(([^()]+)\)\s*$", line)
        if m:
            cur = stem(m.group(1))
            continue
        m = re.search(r"^test result: .*finished in ([0-9.]+)s", line)
        if m and cur:
            times[cur] = float(m.group(1))
            cur = None
    return p.wait(), times


def cargo_mode(argv):
    if "--" in argv:
        i = argv.index("--")
        head, args = argv[:i], argv[i + 1:]
    else:
        head, args = argv, []
    if len(head) != 2:
        sys.exit("用法：test-shards.py cargo <树的目录> <耗时表> [-- <给测试程序的参数…>]")
    cwd, table = os.path.abspath(head[0]), os.path.abspath(head[1])
    rc, bins = compile_tests(cwd)
    if bins is None:
        return rc
    groups = plan(read_table(table), sorted({stem(b[0]) for b in bins}))
    if not groups or len(groups) == 1:
        rc, times = run_plain(cwd, args)
        write_table(table, times)
        return rc
    print(f"     test-shards 照上回的耗时分 {len(groups)} 组并起：" + " | ".join(" ".join(g) for g in groups), flush=True)
    times, red = run_groups(cwd, bins, groups, args)
    write_table(table, times)
    if red:
        print(f"error: {len(red)} target{'s' if len(red) > 1 else ''} failed:")
        for pkg in sorted(red):
            print(f"    `-p {pkg} --lib`")
        return 101
    return 0


def segs_mode(argv):
    if len(argv) != 2:
        sys.exit("用法：test-shards.py segs <整趟记录目录> <段名>")
    d, seg = argv
    pat = re.compile(r"^\[" + re.escape(seg) + r"(?:-\d+)?\] +墙钟 (\d+)s")
    try:
        logs = sorted((f for f in os.listdir(d) if re.fullmatch(r"\d{8}-\d{6}\.log", f)), reverse=True)
    except OSError:
        logs = []
    totals = []
    for f in logs:
        try:
            with open(os.path.join(d, f), encoding="utf-8", errors="replace") as fh:
                secs = [int(m.group(1)) for m in map(pat.match, fh) if m]
        except OSError:
            continue
        if secs:
            totals.append(sum(secs))
            if len(totals) == SEG_LOGS:
                break
    if not totals:
        print(1)
        return 0
    print(min(MAX_SEGS, max(1, math.ceil(statistics.median(totals) / SEG_TARGET))))
    return 0


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    verb, rest = sys.argv[1], sys.argv[2:]
    if verb == "cargo":
        return cargo_mode(rest)
    if verb == "segs":
        return segs_mode(rest)
    if verb == "plan":
        if not rest:
            sys.exit("用法：test-shards.py plan <耗时表> <程序名…>")
        groups = plan(read_table(rest[0]), rest[1:]) or [rest[1:]]
        for g in groups:
            print(" ".join(g))
        return 0
    sys.exit(f"test-shards.py：不认识 {verb}（只认 cargo · plan · segs）")


if __name__ == "__main__":
    sys.exit(main())
