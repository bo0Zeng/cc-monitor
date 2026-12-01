#!/usr/bin/env bash
# 判据：测试跑的时候不往仓工作树里写（夹具 · 探针落系统临时目录）。
#
# 仓里全仓判据共用的那份文件清单收没跟踪、也没被忽略的文件；测试往仓里写了又删，干净克隆里另一条判据就会列进它、
# 读时它已没了而转红。本脚本用 bwrap 把仓工作树只读挂载，在 strace 底下跑壳与后端两棵的 `cargo test --workspace --lib`
# 和整套 vitest：凡是往仓里建 · 写 · 改名的系统调用都撞只读（写了又删也算，测试自己吞了错误也算），
# strace 记下的那几个路径就是证据；因此而红的测试另行点名。只判这三样跑的测试（集成测试 · doctest · e2e 不在内）。
#
# 可写的只有两类，都从仓里派生、不手写：
#   - 跟踪着的 `.gitignore` 挡着的、此刻已在的路径（不认本机 `info/exclude`）：`.build/` · `node_modules/` 这类。
#     工作树里有没跟踪或改过没提交的 `.gitignore` ⇒ 判不了（它会把本该只读的地方放成可写）；
#     挡着、但此刻还不在的路径照旧只读（会误报红，不会误报绿）；挡着的软链本身不挂（施工树里指向别棵树的 `node_modules`）：
#     链到仓外的，目标本来就可写；链到仓内的，目标照它自己那一格；
#   - `generated/` 目录下跟踪着的每一份文件，逐份可写（生成物测试原地重写它们）；那几个目录本身照旧只读，新建一份照样红。
# 「跟踪着」「没提交的 .gitignore」读树况（tree-facts.sh，编译机上的树没有 .git）；「挡不挡」拿一个空 git 目录只当匹配器问。
# 判的是跑测试的时候：两棵树先在只读挂载外面编好（构建脚本照常写 `.gitignore` 挡着的地方），再只读着跑。
# 两棵树的测试经 test-shards.py 起：照这一段自己的耗时表（`.build/worktree-ro/test-shards-<段>.tsv`）把测试程序分组并起，
#   量不到 ⇒ 一回 `cargo test`；strace `-f` 跟到它起的每个测试程序。
#
# 用法：在仓里任一处 `bash tests/scripts/worktree-ro.sh [shell] [backend] [vitest]`，判的是当前目录所在的那棵树；不带段 ⇒ 三段都跑。
# 退出：0 没有往仓里写的 · 1 有 · 2 判不了（没有 bwrap / strace / 起不来 / 只读没生效 / 自检没认出）
#       · 3 没有往仓里写的、却有别的红（那几条红在半路，后面写没写看不到）
set -uo pipefail

cant() { printf '判不了：%s\n' "$1"; exit 2; }

# 树况（tree-facts.sh）：作业外在本机问 git 写好，作业里（编译机上没有 .git）只读；印出来的是仓根
root=$(bash "$(dirname "${BASH_SOURCE[0]}")/tree-facts.sh") || cant "没有树况（tests/scripts/tree-facts.sh）"
root=$(cd "$root" && pwd -P)
facts=$root/.ccm-tree
cd "$root" || cant "进不了 $root"
segs=("$@")
[ ${#segs[@]} -eq 0 ] && segs=(shell backend vitest)
for s in "${segs[@]}"; do
  case "$s" in shell|backend|vitest) ;; *) cant "段只有 shell · backend · vitest，收到「$s」" ;; esac
done
for t in bwrap strace python3; do
  command -v "$t" >/dev/null 2>&1 || cant "这台机器上没有 $t"
done
dirty=$(cat "$facts/gitignore-dirty") || cant "树况里读不到 gitignore-dirty"
[ -z "$dirty" ] || cant "工作树里有没跟踪或改过没提交的 .gitignore：$dirty"

out=$root/.build/worktree-ro
mkdir -p "$out"
# 问「`.gitignore` 挡不挡」用一个空的 git 目录配本树当工作树：只把 git 当 `.gitignore` 的匹配器，不要、也不读这棵树的 .git
#   （编译机上的树没有）；不读本机 `info/exclude` 与全局忽略。
bare=$out/ignore-git
[ -d "$bare" ] || git init -q --bare "$bare" || cant "建不了问忽略用的空 git 目录"
# 跟踪着的文件：树况的索引那一份，一份一条（NUL 分隔）
tracked=$out/tracked
while IFS= read -r -d '' rec; do printf '%s\0' "${rec#*$'\t'}"; done < "$facts/stage" > "$tracked" ||
  cant "树况里读不到 stage"
scrub() { bash "$root/tests/scripts/session-scrub.sh" "$@"; }
tree_of() { case "$1" in shell) echo src/frontend/shell ;; backend) echo src/backend ;; esac; }
for s in "${segs[@]}"; do
  case "$s" in
    vitest)
      if [ ! -x node_modules/.bin/vitest ]; then
        npm ci --prefer-offline --no-audit --no-fund >"$out/npm-ci.log" 2>&1 || cant "npm ci 失败（$out/npm-ci.log）"
      fi ;;
    *)
      (cd "$(tree_of "$s")" && CARGO_TARGET_DIR="$out/target-$s" scrub cargo test --workspace --lib --no-run) >"$out/$s-build.log" 2>&1 ||
        cant "$s 那棵编不过（$out/$s-build.log）" ;;
  esac
done

# 一棵树（第一个参数是它的根，第二个是它跟踪着的文件清单）里可写的那两类（见顶上），照 bwrap 的参数写出（NUL 分隔）。
#   `.gitignore` 挡着、此刻在的路径照空 git 目录问出来（那里没有索引，跟踪着的也会列出：照清单摘掉跟踪着的文件与装着跟踪文件的目录）。
writable_binds() {
  local top=$1 list=$2 p
  git --git-dir="$bare" --work-tree="$top" -c core.excludesFile=/dev/null ls-files -z --others --ignored --exclude-per-directory=.gitignore --directory |
    python3 -I -c '
import bisect, sys
tracked = sorted(p for p in open(sys.argv[1], "rb").read().split(b"\0") if p)
known = set(tracked)
for e in sys.stdin.buffer.read().split(b"\0"):
    if not e or e in known:
        continue
    if e.endswith(b"/"):
        i = bisect.bisect_left(tracked, e)
        if i < len(tracked) and tracked[i].startswith(e):
            continue
    sys.stdout.buffer.write(e + b"\0")
' "$list" |
    while IFS= read -r -d '' p; do
      # 软链本身不挂（bwrap 挂不到软链上）：链到仓外的，目标本来就可写；链到仓内的，目标照它自己那一格。
      [ -L "$top/${p%/}" ] && continue
      printf '%s\0' --bind "$top/${p%/}" "$top/${p%/}"
    done
  while IFS= read -r -d '' p; do
    case "/$p" in */generated/*) [ -f "$top/$p" ] && printf '%s\0' --bind "$top/$p" "$top/$p" ;; esac
  done < "$list"
}

# 自检零：拿一棵夹具树派一份可写挂载 —— `.gitignore` 挡着的真目录挂上；挡着的两条软链（链到仓外 · 链到仓内）都不挂；
#   挡着却跟踪着的那一份不挂。
fx=$out/fixture
rm -rf -- "$fx"
mkdir -p "$fx/ign" "$fx/kept" && printf '%s\n' ign/ out-link in-link kept/ >"$fx/.gitignore" && : >"$fx/kept/t" &&
  printf '%s\0' .gitignore kept/t >"$out/fixture-tracked" &&
  ln -s "$out" "$fx/out-link" && ln -s ign "$fx/in-link" || cant "建不了夹具树（$fx）"
fxb=$(writable_binds "$fx" "$out/fixture-tracked" | tr '\0' '\n' | grep -v '^--bind$' | sort -u)
[ "$fxb" = "$fx/ign" ] ||
  cant "自检派错了可写挂载（该挂的只有 $fx/ign、软链本身不该挂），派出来的是：${fxb:-（一条都没有）}"
rm -rf -- "$fx"

# bwrap 的参数从 3 号描述符读（NUL 分隔）：生成物逐份挂成可写，份数上千。
args=$out/bwrap-args
{
  printf '%s\0' --dev-bind / / --ro-bind "$root" "$root"
  [ -d "$root/.git" ] && printf '%s\0' --bind "$root/.git" "$root/.git"
  writable_binds "$root" "$tracked"
  printf '%s\0' --chdir "$root"
} >"$args"

# 只读挂载里、strace 底下起一条命令（先摘掉会话继承来的变量，同 quick-check 每一步）。
# strace 只记失败的、改得了文件系统的那几类系统调用；第一个参数是记到哪一份。
# 只读的那几类（stat · access · readlink · statfs · getxattr 各一族 · chdir · execve）不跟：strace 是一个进程逐个放行
# 被跟踪者的每一次停，node 加载模块的停大半是它们，跟着它们 vitest 的 worker 在 strace 底下起不来。
# 按描述符改的那几个（fchmod · fchown · fsetxattr · fremovexattr · ftruncate · utimensat(fd, NULL)）带 `-y`：描述符后面带出路径（`3</路径>`）；
# bind 一个 AF_UNIX 路径会在文件系统里建出套接字文件，也跟。
# 名字前带 `?` 的：这台的架构或 strace 不认就略过（旧名字只有 x86_64 有，新近的几个老内核没有）。
WRITE_CALLS=?open,openat,?openat2,?creat,?mkdir,mkdirat,?mknod,mknodat,?rmdir,?unlink,unlinkat,?rename,renameat,?renameat2
WRITE_CALLS+=,?link,linkat,?symlink,symlinkat,truncate,ftruncate,?chmod,fchmod,fchmodat,?fchmodat2,?chown,?lchown,fchown,fchownat
WRITE_CALLS+=,?utime,?utimes,?futimesat,utimensat,setxattr,lsetxattr,fsetxattr,removexattr,lremovexattr,fremovexattr
WRITE_CALLS+=,?setxattrat,?removexattrat,bind
ro() {
  local trace=$1; shift
  scrub bwrap --args 3 strace -f -qq -y --seccomp-bpf -e trace="$WRITE_CALLS" -e status=failed -o "$trace" "$@" 3<"$args" </dev/null
}

# 一份 strace 记录里撞了只读的仓内路径（相对路径照写出来、标上）。
denied() {
  python3 -I - "$root" "$1" <<'PY'
import re, sys
root, path = sys.argv[1], sys.argv[2]
seen = []
for line in open(path, encoding="utf-8", errors="replace"):
    if not re.search(r"= -1 (EROFS|EXDEV|EBUSY)\b", line):
        continue
    # 带路径参数的那几个：路径在引号里；按描述符改的那几个（没有引号里的路径）：`-y` 带出的 `N</路径>`。
    quoted = re.findall(r'"((?:[^"\\]|\\.)*)"', line)
    for p in quoted or re.findall(r"\d+<(/[^>]*)>", line):
        if p.startswith(root + "/"):
            p = p[len(root) + 1:]
        elif p.startswith("/"):
            continue
        else:
            p += "（相对路径）"
        if p not in seen:
            seen.append(p)
for p in seen:
    print(p)
PY
}

# 撞了只读的那几个路径分两类：跟踪着的 `.gitignore` 挡着的（共用清单不收它们，不算写仓）· 别的（写仓）。
# 拿上面那个空的 git 目录（$bare）配本树当工作树去问，只读工作树里的 `.gitignore`，不读本机 `info/exclude` 与全局忽略。
split_denied() {
  local p ign
  while IFS= read -r p; do
    [ -n "$p" ] || continue
    case "$p" in *"（相对路径）") printf '写仓\t%s\n' "$p"; continue ;; esac
    # 带一个尾斜杠再问一次：`__pycache__/` 这类只挡目录的规则，问一个此刻不在的路径时只认带斜杠的那一形。
    ign=$(git --git-dir="$bare" --work-tree="$root" -c core.excludesFile=/dev/null check-ignore --no-index -- "$p" "$p/" >/dev/null && echo y)
    if [ "$ign" = y ]; then printf '挡着\t%s\n' "$p"; else printf '写仓\t%s\n' "$p"; fi
  done
}

# 一份测试输出里因只读而红的测试，另列别的红。认法只一份（test-fails.py，快检也用它）：cargo · vitest 的单条失败、
#   文件载不进来 · 未处理错误 · 编不过 · 测试程序被信号杀，那一块里有只读的痕迹 ⇒ 写仓。
classify() {
  python3 -I "$root/tests/scripts/test-fails.py" "$1" | awk -F '\t' 'NF >= 2 { print ($1 == "ro" ? "写仓" : "别的红") "\t" $2 }'
}

# 自检一：只读生效、`.build/` 照样可写。
canary=$root/.worktree-ro-canary
rm -f -- "$canary"
probe=$(ro "$out/self-1.strace" bash -c 'touch "$1" 2>&1; echo "rc=$?"; : >"$2/canary" && echo build-ok' _ "$canary" "$out" 2>&1) ||
  cant "bwrap 或 strace 起不来（多半是这台机器不许用户命名空间或 ptrace）：$probe"
case "$probe" in *"Read-only file system"*"rc=1"*build-ok*) ;; *) cant "只读没生效或 .build 不可写：$probe" ;; esac
[ -e "$canary" ] && cant "金丝雀落进了仓里（$canary）—— 只读没生效"

# 自检二：一条吞了错误的「写了又删」（不红）、一条按描述符改权限（只读打开成了、fchmod 撞只读），strace 那一路要认出两处路径。
ro "$out/self-2.strace" python3 -I -c '
import os, sys
try:
    os.mkdir(sys.argv[1]); os.rmdir(sys.argv[1])
except OSError:
    pass
fd = os.open(sys.argv[2], os.O_RDONLY)
try:
    os.fchmod(fd, os.fstat(fd).st_mode & 0o7777)
except OSError:
    pass
' "$root/.worktree-ro-sample" "$root/.gitignore" >/dev/null 2>&1
self2=$(denied "$out/self-2.strace")
printf '%s\n' "$self2" | grep -qx '.worktree-ro-sample' || cant "自检没从 strace 记录里认出那条写了又删（$out/self-2.strace）"
printf '%s\n' "$self2" | grep -qx '.gitignore' || cant "自检没从 strace 记录里认出那条按描述符改权限（$out/self-2.strace）"

# 自检三：两种测试输出的失败块，认法都认得出因只读而红的那一条。
sample=$out/self-3.txt
printf '%s\n' '---- a::cargo_shape stdout ----' '建探针目录: Os { code: 30, kind: ReadOnlyFilesystem }' '' 'failures:' \
  ' FAIL  |node| tests/x.vitest.ts > 套件 > vitest 那一形' "Error: EROFS: read-only file system, mkdir '/x'" '⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯' >"$sample"
got=$(classify "$sample")
case "$got" in *"写仓	a::cargo_shape"*"写仓	tests/x.vitest.ts > 套件 > vitest 那一形"*) ;; *) cant "自检没认出两种失败块（$sample）：$got" ;; esac

write=0 otherred=0
for s in "${segs[@]}"; do
  log=$out/$s.log trace=$out/$s.strace
  case "$s" in
    # 后端 · 壳经 test-shards.py 起：编一回（挂载外已编好，这里编不出新东西），照这一段自己那份耗时表把测试程序分组并起
    shell | backend) ro "$trace" env CARGO_TARGET_DIR="$out/target-$s" python3 -I "$root/tests/scripts/test-shards.py" cargo "$(tree_of "$s")" "$out/test-shards-$s.tsv" >"$log" 2>&1 ;;
    vitest) ro "$trace" node_modules/.bin/vitest run >"$log" 2>&1 ;;
  esac
  seg_rc=$?
  kinds=$(denied "$trace" | split_denied)
  paths=$(printf '%s\n' "$kinds" | awk -F '\t' '$1=="写仓"{print $2}')
  shielded=$(printf '%s\n' "$kinds" | awk -F '\t' '$1=="挡着"{print $2}')
  found=$(classify "$log")
  red=$(printf '%s\n' "$found" | awk -F '\t' '$1=="写仓"{print $2}')
  other=$(printf '%s\n' "$found" | awk -F '\t' '$1=="别的红"{print $2}')
  if [ -n "$paths" ]; then
    printf '  红   %-8s 往仓里写了（strace 记录 %s）：\n' "$s" "$trace"
    printf '%s\n' "$paths" | sed 's/^/         /'
    if [ -n "$red" ]; then
      printf '         因只读而红的测试：\n'
      printf '%s\n' "$red" | sed 's/^/           /'
    else
      printf '         没有测试因此而红：写的那一条把错误吞了，按上面的路径找\n'
    fi
    write=1
  elif [ -n "$red" ] && [ -z "$shielded" ]; then
    printf '  红   %-8s 有测试报只读而红，strace 却没记到仓内路径（整份输出 %s）：\n' "$s" "$log"
    printf '%s\n' "$red" | sed 's/^/         /'
    write=1
  elif [ -n "$red" ]; then
    printf '  ??   %-8s 有测试报只读而红，撞的只是 .gitignore 挡着、此刻还不在的路径（不算写仓，但挡住了判断）：\n' "$s"
    printf '%s\n' "$shielded" | sed 's/^/         /'
    printf '%s\n' "$red" | sed 's/^/           /'
    otherred=1
  fi
  if [ -z "$paths" ] && [ -z "$red" ] && [ "$seg_rc" -ne 0 ]; then
    printf '  ??   %-8s 有别的红（不是只读引起的；整份输出 %s）：\n' "$s" "$log"
    if [ -n "$other" ]; then printf '%s\n' "$other" | sed 's/^/         /'; else printf '         （没认出是哪一条，看整份输出）\n'; fi
    otherred=1
  elif [ "$seg_rc" -eq 0 ] && [ -z "$paths" ]; then
    printf '  ok   %-8s 没有往仓里写的\n' "$s"
  fi
done

[ $write -eq 1 ] && exit 1
[ $otherred -eq 1 ] && exit 3
exit 0
