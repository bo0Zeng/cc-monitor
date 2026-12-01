#!/usr/bin/env python3
# ruff: noqa: E501
"""两条文案判据**一个进程、一趟普查**跑完，吐一行 JSON 给 vitest（`tests/copy/copy-ledgers.vitest.ts`）。

- **CP1**：存疑带逐条裁决台账 == 普查今天的存疑带（两向集合相等；判法住 `copy-verdicts.py`）。
- **CP2**：全仓**对外字面量零条**（全量抽表的终态），带正控。

# 为什么一趟

人群都借普查 `outward-copy-census.py`：整仓扫一遍（遮注释、找出口、回源码取全文）本机 8–12 秒。
云端 windows runner（4 核）上几趟整仓扫挤在一起会撞期限 ⇒ 这里载**一份**普查、真树只扫**一次**。

# CP2 的人群（本文件不写一条正则，全部借普查与 CP1）

一个源码字面量是对外字面量 ⇔
  ① 它在普查的**主集**里、不在预备队桶，且 `via == "literal"`（出口里的 `copyText` / `copy_text` 调用是 `via == "table"`）；或
  ② 它在普查的**存疑带**里，且 CP1 台账那一行的依据**不是** `[不对外]` 开头（台账里没有的也算 —— 与 CP1「新文案没裁」同时红）。
登记例外（console / tracing 非 error / panic / 预备队 `tracing::error!` / cc-bus 注入 / 台账 `[不对外]`）不另起表，归普查与台账的口径。
契约错只有一句进表（`beContract.malformed.say`），细节是英文诊断 —— 细节里一旦出现汉字，普查照旧数进来 ⇒ CP2 红。

# CP2 · 英文 said（另一格，普查只数带汉字的、看不见它）

`english_said`：生产 Rust 里 `Said::new(<码>, format!("…"))` 且格式串不含汉字的每一处（`文件\t格式串`，去重）。
欠账 `ENGLISH_SAID_DEBT` 只许删：`english_said_extra`（欠账外多出的）· `english_said_gone`（欠账里已不在的）任一非空 ⇒ CP2 不齐。
正控 `english_said_probe`：临时树里一句英文 said ＋ 一句带汉字的 ＋ 一句经 `malformed_said` 的 ＋ 注释里的一句，恰好认出头一句。

# CP2 的反空真（终态是零条，所以「零命中」本身证明不了尺子切到了东西）

- `via_table`：普查同一趟认出的出口取文口调用条数 > 0；
- `is_copy_text`：普查认得纯符号串（「符号也进表」）的固定样本；
- `static_faces`：临时树里一份 css ＋ 一份入口 html，普查**恰好**认出那几句（注释 · 脚本 · `var(--x)` 不算）；
- `probe`：临时树里一份 `src/backend/probe.rs`（一句 `Err(format!("中文"))` ＋ 一句经表取文的），同一套人群定义**恰好**认出那一条；
- `scope_files`：`src/backend/` ∪ `src/common/` 里扫到的生产文件数过地板。

# 跑法

    python3 tests/evidence/CP-copy-judges.py --json     # 一行：{"CP1": {…}, "CP2": {…}}
    python3 tests/evidence/CP-copy-judges.py --list     # 逐条列出今天的对外字面量（该是空的）

退出码：两条里最坏的那一个（0 齐 · 1 不相等 / 有字面量 · 3 空转）。
"""

import contextlib
import importlib.util
import io
import json
import re
import sys
import tempfile
from pathlib import Path, PurePosixPath, PureWindowsPath

# 印出去的 JSON 带汉字（`ensure_ascii=False`）。Windows 上 python 的标准输入输出默认不是 UTF-8（cp1252 一类）⇒ 不钉住就当场
# UnicodeEncodeError。调用方一律按 UTF-8 收，钉在这一处（同 tests/scripts/gate-affected/plan.py），不靠各调用方设环境。
for _stream in (sys.stdin, sys.stdout, sys.stderr):
    if hasattr(_stream, "reconfigure"):
        _stream.reconfigure(encoding="utf-8")

HERE = Path(__file__).resolve().parent

BACKEND_SCOPE = ("src/backend/", "src/common/")
SCOPE_FILES_FLOOR = 100
COPY_TEXT_SAMPLES = ("✕", "↗", " · ", "关闭", "{…}：{…}", "x", "—")
STATIC_PROBE_CSS = '.a::before { content: "▸ "; }\n.b::after { content: var(--m); }\n/* content: "注释里的字" */\n.c::after { content: "\\2713"; }\n'
STATIC_PROBE_HTML = '<!doctype html><html><head><title>某窗口</title><!-- 注释里的字 --></head><body><p>正文</p><script>const s = "脚本里的字";</script></body></html>\n'
PROBE_SRC = (
    "pub fn a() -> Result<(), String> {\n"
    '    Err(format!("探针：这一句是对外字面量 {}", 1))\n'
    "}\n"
    "pub fn b() -> Result<(), String> {\n"
    '    Err(copy_core::copy_text("beProbe.b.say", &[]))\n'
    "}\n"
)
PROBE_WANT = ["探针：这一句是对外字面量 {}"]

# 英文 said：`Said::new(<码>, format!("…"))` 且格式串不含汉字 —— 给人的那一句是英文、不从文案表来（普查只数带汉字的，看不见它）。
#   经 `malformed_said(&format!(…))` 的契约错不是这一形（调用方是我们自己的代码，英文诊断是定了的）。
#   按（文件 · 格式串）认，不按次数、不带行号。射程同普查（`production_files`，遮注释、剥测块），只看 `.rs`。
ENGLISH_SAID = re.compile(r'\bSaid::new\(\s*"[^"\\]*"\s*,\s*format!\(\s*"((?:[^"\\]|\\.)*)"')
HAN = re.compile(r"[\u3400-\u9fff]")
# 欠账：今天还这样写着、要改成从文案表取的那几处（`文件\t格式串`）。只许删：改好一处删一行；多出一处 CP2 当场红。
ENGLISH_SAID_DEBT: tuple[str, ...] = (
    "src/backend/control/bus/envelope.rs\t`act` {:?} needs `re` (the message id it follows)",
    "src/backend/control/bus/envelope.rs\t`from` is not a session id: {:?}",
    "src/backend/control/bus/envelope.rs\t`re` is not a message id: {r:?}",
    "src/backend/control/bus/envelope.rs\t`refs` item has no known shape (path · pb:<slice>/<cell> · msg:<id> · commit:<hash> · URL): {bad:?}",
    "src/backend/control/bus/envelope.rs\t`tier` must be 1 or 2, got {tier}",
    "src/backend/control/bus/envelope.rs\t`title` must be one non-empty line of at most {TITLE_MAX_CHARS} chars, got {chars} chars: {title:?}",
    "src/backend/control/bus/envelope.rs\t`to` is not a session id: {:?}",
    "src/backend/control/bus/envelope.rs\tbody is {} bytes, limit {}",
    "src/backend/control/bus/rules.rs\tsame letter as {} sent {} ms ago to {:?}",
    "src/backend/control/bus/rules.rs\t{RATE_GLOBAL} letters on this machine within {RATE_WINDOW_MS} ms",
    "src/backend/control/bus/rules.rs\t{RATE_PAIR} letters from {:?} to {:?} within {RATE_WINDOW_MS} ms",
    "src/backend/control/bus/scope.rs\t`to` {to:?} is in none of the sender's groups: {names:?}",
    "src/backend/control/bus/scope.rs\tgroup roster not read: {why}",
    "src/backend/control/bus/store.rs\tline {to} is not the one the token saw (inbox has {total} lines)",
    "src/backend/control/bus/store.rs\tnot a peek token: {token:?}",
    "src/backend/control/bus/store.rs\tto={to} is not past from={cur} and the inbox ({total} lines) was not cut",
    "src/backend/control/bus/store.rs\ttoken says from={from}, the position is already {cur}",
    "src/backend/observe/session_terminals.rs\tmanaged terminal: {e}",
    "src/backend/observe/session_terminals.rs\ttmux list-clients: {}",
    "src/backend/wire/outcome/mod.rs\toutcome of {cmd} {key} does not read as this command's reply: {e}",
    "src/backend/wire/outcome/mod.rs\tthe reply of {} {} does not serialize: {e}",
    "src/backend/wire/outcome/mod.rs\tthe request does not serialize: {e}",
)
ENGLISH_SAID_PROBE_SRC = (
    "pub fn a(e: E) -> Said {\n"
    '    Said::new("failed", format!("probe failed: {e}"))\n'
    "}\n"
    "pub fn b(e: E) -> Said {\n"
    '    Said::new("failed", format!("探针失败 {e}"))\n'
    "}\n"
    "pub fn c(e: E) -> Said {\n"
    '    Said::new("bad_args", malformed_said(&format!("args: {e}")))\n'
    "}\n"
    "// Said::new(\"x\", format!(\"in a comment\"))\n"
)
ENGLISH_SAID_PROBE_WANT = ["src/backend/probe.rs\tprobe failed: {e}"]


def _load(name: str, file: str):
    spec = importlib.util.spec_from_file_location(name, HERE / file)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def share_real_tree(census) -> None:
    """让这份普查对**真树**的 `scan` 只算一次；别的根（临时树）照常现扫。"""
    real = Path(census.SRC_ROOT)
    orig = census.scan
    memo: list = []

    def scan_once(root):
        if Path(root) != real:
            return orig(root)
        if not memo:
            memo.append(orig(root))
        return memo[0]

    census.scan = scan_once


def _json_of(fn) -> tuple[int, dict]:
    """CP1 的 `run_check(..., as_json=True)` 把读数印成一行 JSON：接住它，不另造一份读数形状。"""
    buf = io.StringIO()
    with contextlib.redirect_stdout(buf):
        rc = fn()
    return rc, json.loads(buf.getvalue().strip().split("\n")[-1])


def repo_rel(rel: str) -> str:
    # 普查对仓外临时树给绝对路径（POSIX `/tmp/…` 与 Windows `C:/…/Temp/…`）⇒ 取 `/src/` 之后那一截。
    if (PurePosixPath(rel).is_absolute() or PureWindowsPath(rel).is_absolute()) and "/src/" in rel:
        rel = "src/" + rel.split("/src/", 1)[1]
    return rel


def in_backend_scope(rel: str) -> bool:
    return repo_rel(rel).startswith(BACKEND_SCOPE)


def english_said(census, root) -> list:
    """→ 排好序的 `文件\t格式串`（去重）：`root` 底下生产 Rust 里格式串不含汉字的 `Said::new(码, format!(…))`。"""
    got = set()
    for path, rel in census.production_files(Path(root)):
        if path.suffix != ".rs":
            continue
        try:
            masked = census.drop_cfg_test_items(census.masked_source(path, "rs"))
        except (UnicodeDecodeError, OSError):
            continue
        for m in ENGLISH_SAID.finditer(masked):
            if not HAN.search(m.group(1)):
                got.add(f"{repo_rel(rel)}\t{m.group(1)}")
    return sorted(got)


def english_said_probe(census) -> list:
    with tempfile.TemporaryDirectory() as td:
        root = Path(td) / "src"
        (root / "backend").mkdir(parents=True)
        (root / "backend" / "probe.rs").write_text(ENGLISH_SAID_PROBE_SRC, encoding="utf-8")
        return english_said(census, root)


def outward_literals(cp1, census, band) -> list:
    """→ [dict(file, line, text, src)]：今天源码里全部对外字面量（人群定义见头注）。"""
    entries = census.scan(census.SRC_ROOT)[2]
    out = [
        dict(file=e["file"], line=e["line"], text=e["text"], src="主集·" + e["sink"])
        for e in entries
        if e["bucket"] not in census.RESERVE_BUCKETS and e.get("via", "literal") == "literal"
    ]
    rows, _p = cp1.read_ledger(cp1.LEDGER)
    lk = {cp1.key_of(r["file"], r["text"], r["occ"]): r for r in rows}
    for b in band:
        r = lk.get(cp1.key_of(b["file"], b["text"], b["occ"]))
        if r is not None and r["basis"].startswith("[不对外]"):
            continue
        out.append(dict(file=b["file"], line=b["line"], text=b["text"],
                        src="存疑带·" + ("台账没有" if r is None else r["basis"][:6])))
    return out


def static_probe(census) -> list:
    with tempfile.TemporaryDirectory() as td:
        src = Path(td) / "src"
        src.mkdir()
        (src / "a.css").write_text(STATIC_PROBE_CSS, encoding="utf-8")
        (Path(td) / "index.html").write_text(STATIC_PROBE_HTML, encoding="utf-8")
        _files, got = census.scan_static_faces(src)
    return sorted(f"{e['sink']}:{e['kind']}:{e['text']}" for e in got)


def literal_probe() -> list:
    """异源正控：临时树里现造一份 `src/backend/probe.rs`；另载一份 CP1 与普查（不碰真树那一份），同一套人群定义去数。"""
    cp1 = _load("cp1_copy_verdicts_probe", "copy-verdicts.py")
    census = cp1.load_census()
    with tempfile.TemporaryDirectory() as td:
        root = Path(td) / "src"
        (root / "backend").mkdir(parents=True)
        (root / "backend" / "probe.rs").write_text(PROBE_SRC, encoding="utf-8")
        census.SRC_ROOT = root
        lits = outward_literals(cp1, census, cp1.doubt_band(census, root))
    return sorted(x["text"] for x in lits)


def cp2_report(cp1, census, band) -> tuple[int, dict]:
    lits = outward_literals(cp1, census, band)
    scanned = census.scan(census.SRC_ROOT)
    rep = dict(
        literals=[f"{x['file']}:{x['line']}\t{x['src']}\t{x['text'][:100]}" for x in lits][:60],
        literal_count=len(lits),
        via_table=sum(1 for e in scanned[2] if e.get("via") == "table" and e["bucket"] not in census.RESERVE_BUCKETS),
        is_copy_text={t: census.is_copy_text(t) for t in COPY_TEXT_SAMPLES},
        static_faces=static_probe(census),
        probe=literal_probe(),
        scope_files=sum(1 for _p, rel in scanned[0] if in_backend_scope(rel)),
        scope_files_floor=SCOPE_FILES_FLOOR,
    )
    eng = english_said(census, census.SRC_ROOT)
    debt = set(ENGLISH_SAID_DEBT)
    rep.update(
        english_said=eng,
        english_said_extra=[x for x in eng if x not in debt],
        english_said_gone=sorted(debt - set(eng)),
        english_said_probe=english_said_probe(census),
    )
    rep["empty"] = (
        rep["via_table"] == 0
        or rep["scope_files"] < SCOPE_FILES_FLOOR
        or rep["probe"] != PROBE_WANT
        or rep["english_said_probe"] != ENGLISH_SAID_PROBE_WANT
    )
    bad = bool(lits or rep["english_said_extra"] or rep["english_said_gone"])
    rep["ok"] = not rep["empty"] and not bad
    return (3 if rep["empty"] else 1 if bad else 0), rep


def main() -> int:
    cp1 = _load("cp1_copy_verdicts", "copy-verdicts.py")
    census = cp1.load_census()
    share_real_tree(census)

    with contextlib.redirect_stdout(io.StringIO()):   # 普查与量具中途的人读输出不进这一行 JSON
        band = cp1.doubt_band(census)
        rc2, r2 = cp2_report(cp1, census, band)

    if "--list" in sys.argv:
        print("\n".join(r2["literals"]) or "（零条）")
        return rc2
    # CP1 的 `aria_kind_check` 读 `LAST_MAIN`（真树那一趟 `doubt_band` 填的）；临时树的正控另载一份 CP1，不覆盖它。
    rc1, r1 = _json_of(lambda: cp1.run_check(band, cp1.LEDGER, True, census=census))

    print(json.dumps({"CP1": r1, "CP2": r2}, ensure_ascii=False))
    return max(rc1, rc2)


if __name__ == "__main__":
    if "--json" not in sys.argv and "--list" not in sys.argv:
        print("用法：python3 tests/evidence/CP-copy-judges.py --json | --list（CP1 人读请跑 copy-verdicts.py）", file=sys.stderr)
        sys.exit(2)
    sys.exit(main())
