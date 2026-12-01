#!/usr/bin/env bash
# 这棵树的 node_modules 没装好 ⇒ npm ci（新树 · 送去编译机的树都不带它；lock 改了的树也重装）。快检与门禁要 node 的那几步之前都调这一份，不另写。
# 装好了只认一样：npm 装完才写的 `node_modules/.package-lock.json` 在、且不比 `package-lock.json` 旧
# （lock 内容一改——git 合进来、送源码按内容比改了才重写——它的修改时刻就新过上回装完的那一份）。
# 用法：bash tests/scripts/node-modules-ready.sh <仓根>；退 0 ＝ 在了（本来就在或装好了），非 0 ＝ npm ci 没成（它的输出照原样印）。
# 同一棵树上几路同时跑：在树里一把 flock 底下一次一个装，后来的等它装完、装好了就不再装。锁的描述符不进 npm。
# npm 的缓存目录照调用方给的 `npm_config_cache`（快检换了 HOME，自己先定下真家里那一份再传进来）。
set -u
root=${1:?用法：node-modules-ready.sh <仓根>}
cd "$root" || exit 2
installed() { [ -e node_modules/.package-lock.json ] && ! [ package-lock.json -nt node_modules/.package-lock.json ]; }
installed && exit 0
mkdir -p .build || exit 2
{ flock 9 || exit 2; installed && exit 0; npm ci --prefer-offline --no-audit --no-fund 9>&-; } 9>.build/npm-ci.lock
