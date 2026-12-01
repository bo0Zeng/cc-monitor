"""树况的读法（Python 这一侧只这一处）：编译机上没有 `.git`，作业里的脚本与判据要的文件清单 · 索引照树根 `.ccm-tree/` 读，
那几份由 `tests/scripts/tree-facts.sh` 在本机写好（格式见它的开头）。

用法（调用方先把这一份的目录放进 `sys.path`）：
    import tree_facts
    tree_facts.files(root)    跟踪的 ＋ 没跟踪又没忽略的，仓根相对路径（照写下的先后）
    tree_facts.staged(root)   索引里的路径（集合）
读不到 ⇒ 抛 `tree_facts.Missing`，那一句写着是哪一份、先跑什么；调用方照自己的退法说出去，不当零条。
"""
from pathlib import Path


class Missing(Exception):
    pass


def _read(root, name):
    p = Path(root) / ".ccm-tree" / name
    try:
        return p.read_bytes().decode("utf-8")
    except (OSError, UnicodeDecodeError) as e:
        raise Missing("读不到树况 %s（%s）—— 先在本机跑 tests/scripts/tree-facts.sh" % (p, e)) from e


def files(root):
    return [f for f in _read(root, "files").split("\0") if f]


def staged(root):
    return {r.split("\t", 1)[1] for r in _read(root, "stage").split("\0") if "\t" in r}
