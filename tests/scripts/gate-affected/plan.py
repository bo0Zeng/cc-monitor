#!/usr/bin/env python3
"""gate-affected 的挑格那一半：读改动路径（stdin 一行一条）＋ 映射表 tests/scripts/gate-affected/map ＋ 仓里现状，印出计划。

用法：git diff --name-status -M <基>...HEAD | python3 tests/scripts/gate-affected/plan.py <仓根> [--quiet] [--trust-ci] [--base <基>]
  --base <基>：一份文件跟基比只差版本号那几行（减的是基上 package.json 的版本、加的是 HEAD 上的）⇒ 按表里 `:version` 那一行判，
              不按它自己的路径判（每一版都打版本号；不这样，打了版本号的那几份把补丁档与 CI 都判成全量）。不给 ⇒ 照路径判。
  --trust-ci：CI（推候选分支 next 后）会跑的格这一趟不跑，只跑恒跑的便宜格 ＋ 被改到的、CI 上没有的格
              ＋ @keep-local 那几格 ＋ 被改到被测对象的 e2e 套件（逐套算，见现算规则 ②）。
输出：逐条路径 → 组 · 理由；末尾机读：
  PLAN-WHY: <格> <头一条挑上它的路径 | @恒跑的组>   （每个挑上的格一行；mode=full 时是 PLAN-WHY: FULL <路径>）
  PLAN-MODE: affected | full | none
  PLAN-CELLS: <空格分隔的格名>      （mode=full 时为空：调用方不带 GATE_ONLY）
  PLAN-WIN11: 要 <头一条要它的路径> | 不要   （Win11 真机手测：命中的行里有 @win11 标注、或表不认识这条路径 ⇒ 要）
  PLAN-CI-JOBS:  <job…>             （只在带 --ci-jobs 时：ci.yml 里盖到挑上的格的那几个 job；全量 ⇒ 全部。ci.yml 的 changes job 照它起 job）
截图那一用：`plan.py <仓根> --shots`：stdin 同上，印 `PLAN-SHOTS: all` 或 `PLAN-SHOTS: <场景文件…>`（相对 tests/shots/；空 ＝ 一张不截）。
  照表里 `@shot-<名>` 那几组：一条路径命中的各行里的截图组取并集，一个都没写（或表不认识这条路径）⇒ all。
另一用：`plan.py <仓根> --cover <格>`：stdin 是一行一条的仓内路径，印出改了不会挑上这一格的那几条（`COVER-MISS: <路径>`），
  退出码 1 = 有。读某一格的人（例：手机树里字面写到的仓外路径）拿它核表漏没漏。
再一用：`plan.py <仓根> --unknown`：不读 stdin，拿树况索引里每一条被跟踪的路径对表，表一行都没命中的印 `UNKNOWN: <路径>`、退 1；
  全认识 ⇒ 印 `map-known: <条数> passed`、退 0。快检 static 段每趟跑它（表不认识的路径会把每趟快检拖成全量）。
gate.sh · ci.yml · package.json 读的是本脚本所在那棵树的（表与它对账的格同源）；改动路径与 Rust 归属读 <仓根>。
退出码：0 出了计划；2 映射表与 gate.sh 对不上（表过期，停下来修表，不猜），或 <仓根> 下没有树况（`.ccm-tree/`，tree-facts.sh 写）。
"""
import os, re, sys, fnmatch, subprocess, tomllib
from collections import defaultdict

# 读进来的路径与印出去的理由都有汉字。Windows 上 python 的标准输入输出默认不是 UTF-8（cp1252 一类）⇒ 不钉住就当场
# UnicodeEncodeError / 乱码。调用方一律按 UTF-8 收发，钉在这一处（同 tests/evidence/offline-cache-check.py），不靠各调用方设环境。
for _stream in (sys.stdin, sys.stdout, sys.stderr):
    if hasattr(_stream, "reconfigure"):
        _stream.reconfigure(encoding="utf-8")

HERE = os.path.dirname(os.path.abspath(__file__))
MAP = os.path.join(HERE, "map")
root = sys.argv[1]
quiet = "--quiet" in sys.argv
trust_ci = "--trust-ci" in sys.argv
cover = sys.argv[sys.argv.index("--cover") + 1] if "--cover" in sys.argv else None
base_rev = sys.argv[sys.argv.index("--base") + 1] if "--base" in sys.argv else None
CONF = os.path.normpath(os.path.join(HERE, "..", "..", ".."))
os.chdir(root)

def out(s=""):
    if not quiet:
        print(s)

# ── 读表 ──
groups, rules = {}, []
for ln, line in enumerate(open(MAP, encoding="utf-8"), 1):
    line = line.rstrip("\n")
    if not line.strip() or line.lstrip().startswith("#"):
        continue
    if line.startswith("@"):
        name, *cells = line[1:].split()
        groups[name] = cells
        continue
    parts = line.split(None, 2)
    if len(parts) < 2:
        print(f"gate-affected/map 第 {ln} 行认不出来：{line!r}", file=sys.stderr); sys.exit(2)
    pat, gs = parts[0], parts[1]
    why = parts[2].strip() if len(parts) > 2 else ""
    rules.append((pat, [] if gs == "-" else gs.split(","), why, ln))

def glob_re(p):
    i, r = 0, ""
    while i < len(p):
        if p.startswith("**/", i): r += "(?:.*/)?"; i += 3
        elif p.startswith("**", i): r += ".*"; i += 2
        elif p[i] == "*": r += "[^/]*"; i += 1
        elif p[i] == "?": r += "[^/]"; i += 1
        else: r += re.escape(p[i]); i += 1
    return re.compile(r + r"\Z")
rules = [(glob_re(p), p, gs, why, ln) for p, gs, why, ln in rules]
def map_knows(p):
    """表认识这条路径：至少命中一行（只看表里的行，现算规则不算）。不认识 ⇒ judge 判全量、--unknown 报出来。"""
    return any(rx.match(p) for rx, *_ in rules)

# ── 与 gate.sh 对账：表里每个格名都得是盘上真有的格；盘上有、表里没提的格按恒跑 ──
gate = open(os.path.join(CONF, "tests/scripts/gate.sh"), encoding="utf-8").read()
cells_on_disk = []
for m in re.finditer(r"^(?:run_gate|run_gate_sum|run_e2e)\s+([A-Za-z0-9_-]+)|^if gate_wants ([A-Za-z0-9_-]+)", gate, re.M):
    n = m.group(1) or m.group(2)
    if n not in cells_on_disk:
        cells_on_disk.append(n)
known = set(cells_on_disk)
# 截图组（`shot-` 起头）：组员是 tests/shots/ 下定义场景的文件，不是门禁格；核它们在不在（同 gate.sh，核本脚本所在那棵树）
SHOT = {g for g in groups if g.startswith("shot-")}
for g in sorted(SHOT):
    for f in groups[g]:
        if not os.path.isfile(os.path.join(CONF, "tests/shots", f)):
            print(f"gate-affected/map：截图组 @{g} 里的场景文件 `{f}` 不在 tests/shots/ 下 —— 表过期了，先改表", file=sys.stderr); sys.exit(2)
for g, cs in groups.items():
    if g in SHOT:
        continue
    for c in cs:
        if c not in known:
            print(f"gate-affected/map：组 @{g} 里的 `{c}` 不是 gate.sh 盘上的格 —— 表过期了，先改表", file=sys.stderr); sys.exit(2)
for _, p, gs, _, ln in rules:
    for g in gs:
        if g != "FULL" and g not in groups:
            print(f"gate-affected/map 第 {ln} 行：组 `{g}` 没有 @ 定义", file=sys.stderr); sys.exit(2)
# 不是「改了跑哪几格」的组，是标注；`@ci-job-<job>` 登记 ci.yml 里自己写命令（不经 GATE_ONLY）的 job 盖哪几格
# `@win11` 是标注：写在它上面的路径改了，发版前要在 Windows 真机上手测（壳 · 终端切换 · 渲染管线）。
META = {"keep-local", "win11"} | {g for g in groups if g.startswith("ci-job-")} | SHOT
for need in ("cheap", "suites", "ci-job-rust", "ci-job-frontend", "win11"):
    if need not in groups:
        print(f"gate-affected/map 缺 @{need}", file=sys.stderr); sys.exit(2)
mentioned = {c for g, cs in groups.items() if g not in META for c in cs}
unmapped = [c for c in cells_on_disk if c not in mentioned]
# CI 跑哪几格：Linux job 的 GATE_ONLY 从 ci.yml 现读（`e2e` 展开成全部套件）＋ 表里登记的 Windows 等价物
ci_yml = open(os.path.join(CONF, ".github/workflows/ci.yml"), encoding="utf-8").read()
ci_cells = set().union(*(groups[g] for g in groups if g.startswith("ci-job-")))
all_suites = re.findall(r"^run_e2e ([A-Za-z0-9_-]+)$", gate, re.M)
for m in re.finditer(r"^\s*GATE_ONLY:\s*(.+)$", ci_yml, re.M):
    for tok in m.group(1).split():
        if tok == "e2e":
            ci_cells |= set(all_suites)
        elif tok in known:
            ci_cells.add(tok)
local_only = [c for c in cells_on_disk if c not in ci_cells]

# --ci-jobs：ci.yml 的各 job 照改到的路径起。job → 它盖的格：经门禁的 job 读它的 GATE_ONLY，自己写命令的读 @ci-job-<job>；
#   一格都没登记的 job（如最前那个 changes）不在名单里。印 `PLAN-CI-JOBS: <job…>`，前后各一个空格（ci.yml 里按 ` <名> ` 找）。
ci_jobs = {}
cur = None
in_jobs = False
for line in ci_yml.splitlines():
    if line.rstrip() == "jobs:":
        in_jobs = True; continue
    m = re.match(r"^  ([a-z][a-z0-9-]*):\s*$", line)
    if in_jobs and m:
        cur = m.group(1); ci_jobs.setdefault(cur, set(groups.get(f"ci-job-{cur}", [])))
        continue
    m = re.match(r"^\s*GATE_ONLY:\s*(.+)$", line)
    if in_jobs and cur and m:
        for tok in m.group(1).split():
            ci_jobs[cur] |= set(all_suites) | {"env-sandbox"} if tok == "e2e" else {tok}
ci_jobs = {j: cs for j, cs in ci_jobs.items() if cs}
def print_ci_jobs(cells):
    if "--ci-jobs" in sys.argv:
        names = [j for j, cs in ci_jobs.items() if cells is None or cs & set(cells)]
        print("PLAN-CI-JOBS: " + " " + " ".join(names) + " ")
always_by = {c: g for g in ("cheap", *([] if trust_ci else ["suites"])) for c in groups[g]}
always = list(always_by) + unmapped

# ── 现算规则 ① ④：Rust 的 include / #[path] 归属 ──
# 跟踪着的文件：读树况的索引那一份（tests/scripts/tree-facts.sh 在本机写好；编译机上没有 .git），不问 git
try:
    _stage = open(os.path.join(root, ".ccm-tree", "stage"), "rb").read()
except OSError as e:
    print(f"plan.py：读不到树况 {os.path.join(root, '.ccm-tree', 'stage')}（{e.strerror}）—— 先在本机跑 tests/scripts/tree-facts.sh", file=sys.stderr)
    sys.exit(2)
tracked = set(r.split(b"\t", 1)[1].decode("utf-8") for r in _stage.split(b"\0") if b"\t" in r)

# --unknown：表认识仓里每一条被跟踪的路径吗（不认识的路径一改就整趟全量）。
if "--unknown" in sys.argv:
    miss = sorted(p for p in tracked if not map_knows(p))
    for p in miss:
        print(f"UNKNOWN: {p}")
    if miss:
        print(f"map-known: 表不认识 {len(miss)} 条被跟踪的路径 —— 在 tests/scripts/gate-affected/map 里给它们补行（照读它的格归组）")
        sys.exit(1)
    print(f"map-known: {len(tracked)} passed")
    sys.exit(0)
WS = {
    "shellrs": ("src/frontend/shell/", "src/frontend/filewin/", "src/common/",
                "src/comms/inward/", "src/comms/outward/", "src/comms/resident-client/",
                "tests/frontend/shell/", "tests/frontend/filewin/", "tests/common/", "tests/comms/"),
    "backendrs": ("src/backend/", "src/comms/outward/", "src/comms/ssh-dial/", "src/comms/egress/", "src/common/",
                  "tests/backend/", "tests/benches/"),
}
owners = defaultdict(set)
for f in tracked:
    if f.endswith(".rs") or f.endswith("Cargo.toml") or f.endswith("Cargo.lock"):
        for g, pre in WS.items():
            if f.startswith(pre):
                owners[f].add(g)
inc_re = re.compile(r'include_(?:str|bytes)!\s*\(\s*"([^"]+)"')
man_re = re.compile(r'include_(?:str|bytes)!\s*\(\s*concat!\s*\(\s*env!\s*\(\s*"CARGO_MANIFEST_DIR"\s*\)\s*,\s*"([^"]+)"')
path_re = re.compile(r'#\[path\s*=\s*"([^"]+)"\]')
def norm(p):
    return os.path.normpath(p).replace(os.sep, "/")
def manifest_dir(f):
    d = os.path.dirname(f)
    while d and not os.path.exists(os.path.join(d, "Cargo.toml")):
        d = os.path.dirname(d)
    return d
edges_path, edges_inc = [], []   # (includer, target)
for f in tracked:
    if not f.endswith(".rs"):
        continue
    try:
        src = open(f, encoding="utf-8", errors="replace").read()
    except OSError:
        continue
    d = os.path.dirname(f)
    for m in path_re.finditer(src):
        stem = os.path.splitext(os.path.basename(f))[0]
        for cand in (norm(os.path.join(d, m.group(1))), norm(os.path.join(d, stem, m.group(1)))):
            if cand in tracked:
                edges_path.append((f, cand))
    for m in inc_re.finditer(src):
        edges_inc.append((f, norm(os.path.join(d, m.group(1)))))
    for m in man_re.finditer(src):
        edges_inc.append((f, norm(os.path.join(manifest_dir(f), m.group(1).lstrip("/")))))
changed_any = True
while changed_any:   # #[path] 引进来的文件归引它的那棵（传递）
    changed_any = False
    for a, b in edges_path:
        if not owners[a] <= owners[b]:
            owners[b] |= owners[a]; changed_any = True
inc_owner = defaultdict(set)
for a, b in edges_inc:
    inc_owner[b] |= owners[a]

# ── 现算规则 ②：e2e 套件从入口顺着摸得到的文件（逐套算：--trust-ci 下被改到被测对象的那几套本机照跑）──
pkg = open(os.path.join(CONF, "package.json"), encoding="utf-8").read()
suites = [c for c in groups.get("e2e", []) if re.search(r"^run_e2e " + re.escape(c) + r"$", gate, re.M)]
HARNESS = {"tests/e2e/assert-pass-floor.sh", "tests/e2e/sandbox-env.sh"}   # 每一套都经它们起、判
# 说明文档（README.md 等）不执行、却点名每一套脚本 ⇒ 不进闭包（进了，一份 README 就把每套连成全部套件）。
e2e_tree = sorted(f for f in tracked if f.startswith("tests/e2e/") and not f.startswith("tests/e2e/weak-net/") and not f.endswith(".md"))
# 前面紧挨着 `/` 也认（`"$REPO/src/shared/bus/scripts"` 那一形）：多认只会多跑一套，少认会漏跑。
tok_re = re.compile(r"(?<![A-Za-z0-9_.-])((?:src|tests)/[A-Za-z0-9_.\-/]+)")
imp_re = re.compile(r"""(?:from|import)\s*\(?\s*["'](\.{1,2}/[^"']+)["']""")
BACKEND_BIN = re.compile(r"cc-monitor-backend")
BACKEND_TEST = re.compile(r"src/backend\b[^\n]*(?:\n[^\n]*){0,6}?\bcargo test\b")
SHELL_TEST = re.compile(r"src/frontend/shell\b[^\n]*(?:\n[^\n]*){0,6}?\bcargo test\b")
def suite_closure(entry):
    """一套 e2e 的入口文件 → (它摸得到的文件与字面引到的路径, 它跑的是哪几样编出来的东西)。"""
    refs, seen, todo = set(), set(), list(entry)
    ws = set()
    while todo:
        f = todo.pop()
        if f in seen or not os.path.isfile(f):
            continue
        seen.add(f); refs.add(f)
        try:
            txt = open(f, encoding="utf-8", errors="replace").read()
        except OSError:
            continue
        if f.startswith("tests/e2e/"):
            for t in e2e_tree:   # 套件脚本按名字调别的 e2e 文件（source / bash / node）
                if t not in seen and os.path.basename(t) in txt:
                    todo.append(t)
            for m in tok_re.finditer(txt):
                t = m.group(1).rstrip("./")
                # 只点到 e2e 目录本身（散文里「见 tests/e2e」）不算引用它下面的每一份；说明文档也不算。
                if t and not t.endswith(".md") and t not in ("tests/e2e", "tests", "src"):
                    refs.add(t)
            # 被测对象里编出来的那几样：起后端二进制 ⇒ 后端那棵的生产源（tests/ 下的不进二进制）；
            #   在后端 / 壳那棵里 cargo test（取渲染器输出、local-backend 的 --ignored 测试）⇒ 那棵的全部源（含 tests/ 下 #[path] 引进 lib 的）。
            if BACKEND_BIN.search(txt): ws.add("backendrs-bin")
            if BACKEND_TEST.search(txt): ws.add("backendrs")
            if SHELL_TEST.search(txt): ws.add("shellrs")
        if f.endswith((".ts", ".mts", ".tsx", ".js", ".mjs")):
            for m in imp_re.finditer(txt):
                t = norm(os.path.join(os.path.dirname(f), m.group(1)))
                for cand in (t, t + ".ts", t + ".mts", t + "/index.ts"):
                    if os.path.isfile(cand):
                        todo.append(cand); refs.add(cand); break
    return refs, ws
suite_refs, suite_ws = {}, {}
for s in suites:
    entry = set(HARNESS)
    m = re.search(r'"test:' + re.escape(s) + r'"\s*:\s*"([^"]+)"', pkg)
    if m:
        for tok in re.findall(r"tests/e2e/[A-Za-z0-9_./-]+", m.group(1)):
            entry.add(norm(tok))
    suite_refs[s], suite_ws[s] = suite_closure(entry)
e2e_refs = set().union(*suite_refs.values()) if suite_refs else set()
def suites_touched_by(p):
    """改了 p 会动到哪几套 e2e 的被测对象：字面引到 / 摸得到它，或它进了那套起的二进制（Rust 源与 include_str! 引进去的文本）。"""
    ws = set(owners.get(p, ())) | set(inc_owner.get(p, ()))
    if "backendrs" in ws and not p.startswith("tests/"):
        ws.add("backendrs-bin")
    hit = []
    for s in suites:
        if any(p == t or p.startswith(t + "/") for t in suite_refs[s]) or (ws & suite_ws[s]):
            hit.append(s)
    return hit

# ── 现算规则 ⑤：手机嵌的 Rust 核心（src/mobile 下的 crate）顺 path 依赖摸到的 crate（含 workspace 根 [patch] 指的）⇒ 手机那一格编它 ──
def path_deps(manifest):
    try:
        data = tomllib.load(open(manifest, "rb"))
    except (OSError, tomllib.TOMLDecodeError):
        return [], None
    tables = [data.get(k, {}) for k in ("dependencies", "build-dependencies")]
    tables += [t.get(k, {}) for t in data.get("target", {}).values() for k in ("dependencies", "build-dependencies")]
    tables += list(data.get("patch", {}).values())
    d = os.path.dirname(manifest)
    deps = [norm(os.path.join(d, v["path"], "Cargo.toml")) for t in tables for v in t.values() if isinstance(v, dict) and "path" in v]
    ws = data.get("package", {}).get("workspace")
    return deps, (norm(os.path.join(d, ws, "Cargo.toml")) if ws else None)
mobile_crates, todo = set(), [f for f in tracked if f.startswith("src/mobile/") and f.endswith("/Cargo.toml")]
while todo:
    m = todo.pop()
    if os.path.dirname(m) in mobile_crates:
        continue
    mobile_crates.add(os.path.dirname(m))
    deps, ws = path_deps(m)
    todo += deps
    if ws:   # workspace 根只取它 [patch] 指的 crate；根目录本身不算手机的输入（根清单 · lock 在表里另写）
        todo += [x for x in path_deps(ws)[0]]

# ── 现算规则 ③：shellcheck 的人群 ──
m = re.search(r"^GATE_SHELLCHECK_GLOBS='([^']*)'", gate, re.M)
sc_globs = m.group(1).split() if m else []

# ── 逐条判 ──
def judge(p, gone):
    """一条改动路径 → (它挑上的组, 理由, e2e 套件)。组里有 FULL ⇒ 整趟全量。"""
    gs, whys = set(), []
    for rx, pat, rgs, why, ln in rules:
        if rx.match(p):
            gs |= set(rgs)
            whys.append(f"{pat}")
    for g in sorted(owners.get(p, ())):
        gs.add(g); whys.append(f"Rust 源 ⇒ {g}")
    # 被 include_str!/include_bytes! 引的文件：内容变了编译不会因此红（引进来的是一段 &str / &[u8]，全仓没有在编译期解析它的 const 求值），
    # 读它的判据在单测里（suites）；只有删掉或改名走了，引它的那棵才会编不过。
    if p in inc_owner and inc_owner[p] and p in gone:
        gs |= inc_owner[p]; whys.append("被 include_str!/include_bytes! 引着却删了 / 改名了 ⇒ " + "/".join(sorted(inc_owner[p])))
    if any(p.startswith(c + "/") for c in mobile_crates):
        gs.add("mobile"); whys.append("手机嵌的 Rust 核心链它 ⇒ mobile")
    if any(p == t or p.startswith(t + "/") for t in e2e_refs):
        gs.add("e2e"); whys.append("e2e 套件读它 ⇒ e2e")
    hit_suites = suites_touched_by(p)
    if hit_suites:
        whys.append(f"{len(hit_suites)} 套 e2e 的被测对象（{' '.join(hit_suites[:4])}{' …' if len(hit_suites) > 4 else ''}）")
    if p.endswith(".sh") or any(fnmatch.fnmatchcase(p, g) for g in sc_globs):
        gs.add("shellcheck"); whys.append("shellcheck 人群")
    if not map_knows(p):
        gs.add("FULL"); whys.append("映射表不认识这条路径")
    return gs, whys, hit_suites

if cover:
    if cover not in known:
        print(f"gate-affected/plan.py --cover：`{cover}` 不是 gate.sh 盘上的格", file=sys.stderr); sys.exit(2)
    if cover in always:
        sys.exit(0)
    miss = []
    for line in sys.stdin:
        p = line.strip()
        if p:
            gs = judge(p, set())[0]
            if "FULL" not in gs and not any(cover in groups[g] for g in gs):
                miss.append(p)
    for p in miss:
        print(f"COVER-MISS: {p}")
    sys.exit(1 if miss else 0)

# 输入：`git diff --name-status -M` 的行（状态\t路径[\t新路径]），也收裸路径（按「改了内容」算）。
paths, gone = [], set()   # gone：删掉的、或改名改走的旧路径
for line in sys.stdin:
    f = line.rstrip("\n").split("\t")
    if not f[0].strip():
        continue
    if len(f) == 1:
        paths.append(f[0].strip()); continue
    st = f[0][:1]
    if st == "R" and len(f) >= 3:
        paths += [f[1], f[2]]; gone.add(f[1])
    else:
        paths.append(f[1])
        if st == "D":
            gone.add(f[1])
paths = list(dict.fromkeys(paths))

# ── 只改了版本号那几行的文件：按表里 `:version` 那一行判（--base 给了才认）──
VERSION_PATH = ":version"
def git_out(*args):
    r = subprocess.run(["git", "-c", "core.quotepath=false", *args], capture_output=True, text=True)
    return r.stdout if r.returncode == 0 else None
def pkg_version(rev):
    txt = git_out("show", f"{rev}:package.json")
    m = re.search(r'^  "version":\s*"([^"]+)"', txt or "", re.M)
    return m.group(1) if m else None
version_only = set()
if base_rev:
    old_v, new_v = pkg_version(base_rev), pkg_version("HEAD")
    if old_v and new_v and old_v != new_v:
        ver_line = re.compile(r'^([-+])\s*"?version"?\s*[:=]\s*"([^"]+)"\s*,?\s*$')
        for p in paths:
            if p in gone:
                continue
            diff = git_out("diff", "-U0", base_rev, "HEAD", "--", p)
            # 文件头（`---` / `+++`）只在头一个 `@@` 之前；之后以 `---` · `+++` 起头的是正文里改的行，照算
            body = (diff or "").split("\n@@", 1)
            lines = [l for l in body[1].splitlines()[1:] if l[:1] in ("+", "-")] if len(body) > 1 else []
            ok = bool(lines)
            for l in lines:
                m = ver_line.match(l)
                if not m or m.group(2) != (old_v if m.group(1) == "-" else new_v):
                    ok = False; break
            if ok:
                version_only.add(p)
def as_judged(p):
    return VERSION_PATH if p in version_only else p

if "--shots" in sys.argv:
    def shots_of(p):
        """一条路径要截的截图组；命中的行里一个截图组都没写（含表不认识）⇒ None（全部截）。"""
        s = {g for rx, _, rgs, _, _ in rules if rx.match(p) for g in rgs if g in SHOT}
        return s or None
    per = {p: shots_of(as_judged(p)) for p in paths}
    for p, s in per.items():
        out(f"  {p}\n      → {'全部截' if s is None else (' '.join(sorted(s)) or '不截')}")
    if any(s is None for s in per.values()):
        print("PLAN-SHOTS: all")
    else:
        files = sorted({f for s in per.values() for g in s for f in groups[g]})
        print("PLAN-SHOTS: " + " ".join(files))
    sys.exit(0)

def print_win11():
    print("PLAN-WIN11: " + (f"要 {win11_by}" if win11_by else "不要"))

want = set()
full_why = []
picked_by = {}   # 格 → 头一条挑上它的路径
e2e_hit = set()   # 被改到被测对象的 e2e 套件（--trust-ci 下本机照跑这几套，不只是 @keep-local 写死的那几套）
win11_by = None   # 头一条要 Win11 真机手测的路径
for p in paths:
    q = as_judged(p)
    gs, whys, hit_suites = judge(q, gone)
    if q != p:
        whys.insert(0, "只改了版本号那几行 ⇒ 按 :version 判")
    hits = [rgs for rx, _, rgs, _, _ in rules if rx.match(q)]
    if win11_by is None and (not hits or any("win11" in rgs for rgs in hits)):
        win11_by = p
    e2e_hit.update(hit_suites)
    if "FULL" in gs:
        full_why.append(p)
    want |= gs - {"FULL"} - SHOT
    for g in gs - {"FULL"} - SHOT:
        for c in groups[g]:
            picked_by.setdefault(c, p)
    for c in hit_suites:
        picked_by.setdefault(c, p)
    out(f"  {p}\n      → {', '.join(sorted(gs)) or '只恒跑'}   （{'；'.join(whys)}）")

if unmapped:
    out(f"  ·  gate.sh 里有、表里没提的格按恒跑：{' '.join(unmapped)}")
if not paths:
    out("  ·  与基相比没有改动 ⇒ 只跑恒跑那组")

if full_why and not trust_ci:
    out(f"\n  ⇒ 全量：{len(full_why)} 条路径要全量（{' · '.join(full_why[:6])}{' …' if len(full_why) > 6 else ''}）")
    print(f"PLAN-WHY: FULL {full_why[0]}"); print("PLAN-MODE: full"); print("PLAN-CELLS: "); print_win11(); print_ci_jobs(None); sys.exit(0)
if full_why:   # --trust-ci 下不认识的路径：本机才有的格全跑（CI 那半推了看 CI）
    out(f"\n  ⇒ {len(full_why)} 条路径要全量，--trust-ci 下按「本机才有的格全跑」处理（{' · '.join(full_why[:6])}）")
    want = {g for g in groups if g not in META}
    e2e_hit = set(suites)   # 不认识的路径：哪几套的被测对象动了判不了 ⇒ 全部套件本机照跑
sel = set(always)
for g in want:
    sel |= set(groups[g]) - ((ci_cells - set(groups.get("keep-local", []))) if trust_ci else set())
if trust_ci and e2e_hit:
    sel |= e2e_hit
ordered = [c for c in cells_on_disk if c in sel]
skipped = [c for c in cells_on_disk if c not in sel]
out(f"\n  本机才有、CI 上没有的格：{' '.join(local_only)}")
if trust_ci:
    out("  --trust-ci：被改到但 CI 会跑的格这一趟不跑（推候选分支 next 后看 CI）；例外是被改到被测对象的 e2e 套件，本机照跑")
    out(f"  被改到被测对象的 e2e 套件（{len(e2e_hit)}/{len(suites)}）：{' '.join(c for c in suites if c in e2e_hit) or '（无）'}")
out(f"  ⇒ 跑 {len(ordered)} 格，挡掉 {len(skipped)} 格：{' '.join(skipped) or '（无）'}")
for c in ordered:
    if c in always_by:
        print(f"PLAN-WHY: {c} @{always_by[c]}")
    elif c in picked_by:
        print(f"PLAN-WHY: {c} {picked_by[c] if not full_why else full_why[0]}")
print("PLAN-MODE: " + ("affected" if paths else "none"))
print("PLAN-CELLS: " + " ".join(ordered))
print_win11()
print_ci_jobs(ordered)
