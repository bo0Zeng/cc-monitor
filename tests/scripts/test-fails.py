#!/usr/bin/env python3
"""认一份测试输出里的各条失败：快检（quick-check.sh 的 step）与 worktree-ro.sh 的 classify 共用这一份认法。

用法：python3 -I test-fails.py <输出文件 | ->
一条失败印一行 `<ro|->\t<名>`：第一列是那一块里有没有只读的痕迹（EROFS 一类），名是：
  - cargo 单条失败：测试名（`---- 名 stdout ----` 那一块）
  - vitest 单条失败：`文件 > 套件 > 测试`
  - vitest 整份文件载不进来（` FAIL <文件>` 没有子项）：`<文件>（文件载不进来：<错误头一行>）`
  - vitest 未处理错误：`未处理错误：<错误头一行>（<出自哪份测试文件>）`
  - cargo 一个包编不过：`编不过：<包>：<头一条 error>`
  - cargo 测试程序被信号杀掉：`测试程序被信号杀了：<程序>（signal: …）`
认不出就一行不印。
"""
import re
import sys

src = sys.argv[1] if len(sys.argv) > 1 else "-"
raw = sys.stdin.read() if src == "-" else open(src, encoding="utf-8", errors="replace").read()
text = re.sub(r"\x1b\[[0-9;]*m", "", raw)
RO = re.compile(r"Read-only file system|ReadOnlyFilesystem|EROFS|EXDEV|CrossesDevices|cross-device|Device or resource busy|EBUSY")
RULE = r"^⎯{3,}"
seen = []


def emit(body, name):
    line = ("ro" if RO.search(body) else "-") + "\t" + name.strip()
    if line not in seen:
        seen.append(line)


def head(body):
    for line in body.splitlines():
        if line.strip():
            return line.strip()
    return "（没有错误原文）"


# cargo 单条失败
for m in re.finditer(r"^---- (\S+) stdout ----\n(.*?)(?=^---- \S+ stdout ----|^failures:|\Z)", text, re.S | re.M):
    emit(m.group(2), m.group(1))

# vitest：` FAIL  [项目] 文件 > 套件 > 测试`（项目名无色时写成 `|node|`，有色时是一块底色字），到下一块或分隔线为止；
# 没有 ` > ` 的那一形是整份文件载不进来（后面可带 `[ 文件 ]`）
for m in re.finditer(r"^ FAIL +(?:\S+ +)?(\S+\.[cm]?[jt]sx?)( > [^\n]+)?[^\n]*\n(.*?)(?=^ FAIL +|" + RULE + r"|\Z)", text, re.S | re.M):
    if m.group(2):
        emit(m.group(3), m.group(1) + m.group(2))
    else:
        emit(m.group(3), f"{m.group(1)}（文件载不进来：{head(m.group(3))}）")

# vitest 未处理错误：`⎯ Unhandled Rejection ⎯` · `⎯ Uncaught Exception ⎯` · `⎯ Unhandled Error ⎯` 各一块
blocks = list(re.finditer(r"^⎯+ (Unhandled Rejection|Uncaught Exception|Unhandled Error) ⎯+\n(.*?)(?=" + RULE + r"|\Z)", text, re.S | re.M))
for m in blocks:
    origin = re.search(r'originated in "([^"]+)"', m.group(2))
    emit(m.group(2), f"未处理错误：{head(m.group(2))}" + (f"（{origin.group(1)}）" if origin else ""))
if not blocks:
    m = re.search(r"^⎯+ Unhandled Errors ⎯+\n(.*?)(?=" + RULE + r"|\Z)", text, re.S | re.M)
    if m:
        emit(m.group(1), f"未处理错误：{head(m.group(1))}")

# cargo 一个包编不过：那个包之前最近的一条 error 当错误头
last = 0
for m in re.finditer(r"^error: could not compile `([^`]+)`", text, re.M):
    errs = [e for e in re.findall(r"^(error(?:\[E\d+\])?: .+)$", text[last:m.start()], re.M)
            if not e.startswith("error: aborting")]
    emit(text[last:m.start()], f"编不过：{m.group(1)}：{errs[0] if errs else '（没有 error 原文）'}")
    last = m.end()

# cargo 测试程序被信号杀掉（没跑完，失败清单里没有它）
for m in re.finditer(r"process didn't exit successfully: `([^`]+)` \((signal: [^)]*)\)", text):
    prog = re.sub(r"-[0-9a-f]{8,}$", "", m.group(1).split()[0].rsplit("/", 1)[-1])
    emit("", f"测试程序被信号杀了：{prog}（{m.group(2)}）")

print("\n".join(seen))
