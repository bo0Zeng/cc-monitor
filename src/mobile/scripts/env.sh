# shellcheck shell=bash
# env.sh — 激活隔离的 Android 工具链(只影响当前 shell)。
# 用法:      . ./scripts/env.sh
# 换位置:    CCM_ANDROID_DEV=/d/android-dev . ./scripts/env.sh
#
# 认工具链的先后:
#   1. 设了 CCM_ANDROID_DEV 就只认这个根(<根>/jdk · <根>/sdk),不回退。
#   2. 外面已给了 JAVA_HOME 与 ANDROID_HOME(或只 ANDROID_SDK_ROOT)、都可用 ⇒ 照它们用(开发调度的作业照环境声明给的就是这几格)。
#      GRADLE_USER_HOME · ANDROID_USER_HOME 给了就留着,不另指。给了却不可用 ⇒ 照 3 去探。
#   3. 按序探测根: $HOME/android-dev(Linux/macOS)、/e/android-dev(Git Bash 挂载的 E:\,= bootstrap-android-env.ps1 的默认位置)。
# 走 1 · 3 的,ANDROID_USER_HOME 与 GRADLE_USER_HOME 也指进那个根(不写 ~/.android · ~/.gradle)。
# SDK 里没有 cmdline-tools/latest、SDK 旁边有 cmdline-tools/bin/avdmanager(调度装的那一形:官方 zip 解在 SDK 旁边)⇒
#   那一格进 PATH,AVDMANAGER_OPTS 把 avdmanager 的 SDK 根指回 ANDROID_HOME(它照自己的位置推,推出来是 SDK 的上一级)。
#
# 退出 shell 即复原。
# 校验在任何 export 之前完成 —— 找不到工具链就报错返回,绝不把 shell 指向无效目录。

# 必须 source:直接执行的话变量随子进程消失,是无声空操作,比报错更坏。
# 只在 bash 下认得出来(BASH_SOURCE 是 bash 专有);dash/zsh 执行时抓不到,
# 但那个方向是安全的 —— 漏抓只是让人困惑,不会错杀调用者的 shell。
if [ -n "${BASH_SOURCE:-}" ] && [ "${BASH_SOURCE}" = "$0" ]; then
  echo "env.sh 要 source 才有用(直接执行的话变量随子进程消失):" >&2
  echo "    . ./scripts/env.sh" >&2
  exit 1
fi

# 可用的工具链 = jdk 与 sdk 都在。只有 JDK 没 SDK 撑不起 Android 构建。_ccm_ok <jdk> <sdk>
_ccm_ok() {
  [ -d "$2" ] || return 1
  [ -x "$1/bin/java" ] || [ -x "$1/bin/java.exe" ]  # java.exe: Git Bash
}

_root="" _jdk="" _sdk=""
if [ -n "${CCM_ANDROID_DEV:-}" ]; then
  # 显式指定就只认它、不回退 —— 打错字必须响,静默换个地方会让人以为自己指定生效了。
  if _ccm_ok "$CCM_ANDROID_DEV/jdk" "$CCM_ANDROID_DEV/sdk"; then
    _root="$CCM_ANDROID_DEV"
  else
    echo "env.sh: CCM_ANDROID_DEV=$CCM_ANDROID_DEV 不是可用的工具链根。" >&2
    echo "        要求 <根>/jdk/bin/java 可执行,且 <根>/sdk 是目录。" >&2
    echo "        环境未改动。" >&2
  fi
elif [ -n "${JAVA_HOME:-}" ] && _ccm_ok "$JAVA_HOME" "${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"; then
  _jdk="$JAVA_HOME" _sdk="${ANDROID_HOME:-$ANDROID_SDK_ROOT}"
else
  for _cand in "${HOME:-}/android-dev" /e/android-dev; do
    if _ccm_ok "$_cand/jdk" "$_cand/sdk"; then
      _root="$_cand"
      break
    fi
  done
  if [ -z "$_root" ]; then
    echo "env.sh: 没找到 Android 工具链(外面没给可用的 JAVA_HOME ＋ ANDROID_HOME,已试 ${HOME:-}/android-dev 和 /e/android-dev)。" >&2
    echo "        指定位置: CCM_ANDROID_DEV=/path/to/android-dev . ./scripts/env.sh" >&2
    echo "        装一套:   scripts/bootstrap-android-env.ps1(PowerShell)" >&2
    echo "        环境未改动。" >&2
  fi
fi

if [ -n "$_root" ]; then
  _jdk="$_root/jdk" _sdk="$_root/sdk"
fi
if [ -z "$_sdk" ]; then
  unset -f _ccm_ok
  unset _root _jdk _sdk _cand
  return 1
fi

export JAVA_HOME="$_jdk"
export ANDROID_HOME="$_sdk"
export ANDROID_SDK_ROOT="$ANDROID_HOME"
if [ -n "$_root" ]; then
  export ANDROID_USER_HOME="$_root/android-user"   # 不写 ~/.android
  export ANDROID_AVD_HOME="$ANDROID_USER_HOME/avd"  # avdmanager 与 emulator 对齐 AVD 目录
  # Gradle 缓存也隔离: 不写 ~/.gradle,整套工具链删目录即净。
  export GRADLE_USER_HOME="$_root/gradle-home"
fi

export PATH="$JAVA_HOME/bin:$ANDROID_HOME/platform-tools:$ANDROID_HOME/cmdline-tools/latest/bin:$PATH"
_side="$(dirname "$ANDROID_HOME")/cmdline-tools/bin"
if [ ! -d "$ANDROID_HOME/cmdline-tools/latest/bin" ] && [ -x "$_side/avdmanager" ]; then
  export PATH="$_side:$PATH"
  export AVDMANAGER_OPTS="-Dcom.android.sdkmanager.toolsdir=$ANDROID_HOME/cmdline-tools/latest"
fi

echo "Android 工具链已激活(仅本 shell):"
echo "  JAVA_HOME    = $JAVA_HOME"
echo "  ANDROID_HOME = $ANDROID_HOME"

unset -f _ccm_ok
unset _root _jdk _sdk _cand _side
