#!/usr/bin/env bash
# 冒烟台架的模拟器：无头、KVM，AVD 放台架目录（磁盘上，不放 /tmp 内存盘），adb 用私有端口（不碰本机正在跑的 adb 与真手机）。
# 用法：bash tests/mobile-smoke/emu.sh up|down|env
#   up    没有 AVD 就建（要 SDK 里已装 emulator 与 system-images;android-36;google_apis;x86_64），起模拟器、等开机完。
#         模拟器单独起一个封了内存的 scope（systemd-run --user --scope，MemoryMax 10G），不占 heavy 的槽位。
#         不设 MemoryHigh：模拟器一开机就到 6G 上下，设在那附近的回收节流会把它的线程压在 D 态、adb shell 不回。
#         读数（冒烟调试包一趟，-memory 4096 · swiftshader_indirect，scope 的 memory.current）：开机 5.6G，走完 7.9G —— 客体内存 4.1G 开机就满，
#         宿主那一侧画图的堆一趟涨 2–3G、不往回落；8G 那条线两趟接着跑就被内核按 scope 杀（anon 8.3G）。
#         ⇒ 上限 10G（一趟的峰值留两成），冒烟每趟重起一台（smoke.sh）；客体内存不降（4G 以下 App 在客体里被回收的红更难判）。
#         在开发调度的作业里（环境有 DEVSCHED_JOB）不另起 scope、不 setsid：作业里没有用户 systemd 的总线，模拟器就留在作业那一组里，
#         内存记在这一趟的申请上（申请照上面的读数给够），作业停了它跟着停。
#   down  关模拟器、停私有 adb；还活着的照端口停掉（qemu 命令行里的 -port <模拟器口>）。
#   env   印出要 source 的那几格（ANDROID_* · ANDROID_ADB_SERVER_PORT · ANDROID_SERIAL · PATH）。
# 端口不替人挑：CCM_SMOKE_ADB_PORT（私有 adb server）· CCM_SMOKE_EMU_PORT（模拟器）两个都要给，缺一个就拒、退 2
#   （落到一个默认口上会撞上别的台架、顺手起一个 adb server）。各入口（smoke.sh · device.sh · 门禁那一格）自己定各自的口。
# 工具链照 src/mobile/scripts/env.sh（外面给了 JAVA_HOME · ANDROID_HOME 就用它们，没给默认 $HOME/android-dev）。可改：CCM_SMOKE_AVD_HOME。
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
box=${CCM_SMOKE_BOX:-$root/.build/mobile-smoke/box}
avd_home=${CCM_SMOKE_AVD_HOME:-$box/../avd}
if [ -z "${CCM_SMOKE_ADB_PORT:-}" ] || [ -z "${CCM_SMOKE_EMU_PORT:-}" ]; then
  echo "emu: 要先给端口：CCM_SMOKE_ADB_PORT（adb server）与 CCM_SMOKE_EMU_PORT（模拟器）两个都要设（不落默认口）" >&2
  exit 2
fi
adb_port=$CCM_SMOKE_ADB_PORT
emu_port=$CCM_SMOKE_EMU_PORT
image="system-images;android-36;google_apis;x86_64"

activate() {
  # shellcheck disable=SC1091
  . "$root/src/mobile/scripts/env.sh" >/dev/null
  export ANDROID_AVD_HOME="$avd_home" ANDROID_ADB_SERVER_PORT="$adb_port" ANDROID_SERIAL="emulator-$emu_port"
  export PATH="$ANDROID_HOME/emulator:$PATH"
}

up() {
  activate
  [ -x "$ANDROID_HOME/emulator/emulator" ] || { echo "emu: SDK 里没有 emulator 包（sdkmanager \"emulator\" \"$image\"）" >&2; exit 2; }
  mkdir -p "$avd_home" "$box/logs"
  if [ ! -d "$avd_home/smoke.avd" ]; then
    echo no | avdmanager create avd -n smoke -k "$image" -d pixel_6 --force >/dev/null
  fi
  if ! timeout 5 adb -s "$ANDROID_SERIAL" get-state >/dev/null 2>&1; then
    local emu=(emulator -avd smoke -port "$emu_port" -no-window -no-audio -no-boot-anim -no-snapshot
      -gpu swiftshader_indirect -accel on -memory 4096)
    if [ -n "${DEVSCHED_JOB:-}" ]; then
      # 开发调度的作业里：没有用户 systemd 的总线，也不该出去 —— 留在作业那一组里，内存记在这一趟的申请上，作业停了它跟着停。
      "${emu[@]}" > "$box/logs/emulator.log" 2>&1 &
    else
      setsid systemd-run --user --scope --quiet -p MemoryMax=10G -- "${emu[@]}" > "$box/logs/emulator.log" 2>&1 &
    fi
  fi
  local waited=0
  until timeout 5 adb shell getprop sys.boot_completed 2>/dev/null | grep -q 1; do
    sleep 3; waited=$((waited + 3))
    [ "$waited" -lt 300 ] || { echo "emu: 五分钟没开机（看 $box/logs/emulator.log）" >&2; exit 1; }
  done
  echo "emu: 开机了（$ANDROID_SERIAL，adb 私有端口 $adb_port）" >&2
}

down() {
  activate
  timeout 10 adb emu kill >/dev/null 2>&1 || true
  # 等它真停了（紧跟着 up 的话，还在关的那一台会被当成在跑、拿去接着用）。
  local waited=0
  while timeout 5 adb -s "$ANDROID_SERIAL" get-state >/dev/null 2>&1 && [ "$waited" -lt 60 ]; do sleep 2; waited=$((waited + 2)); done
  adb kill-server >/dev/null 2>&1 || true
  # 关不掉的那一台（adb 不应 · 卡在开机里）照端口停掉：qemu 的命令行带着 `-port <模拟器口>`，别的口的那一台不碰。
  pkill -f -- "qemu-system[^ ]* .*-port $emu_port( |\$)" 2>/dev/null || true
}

case "${1:-}" in
  up) up ;;
  down) down ;;
  env) activate; printf 'export ANDROID_HOME=%q ANDROID_AVD_HOME=%q ANDROID_ADB_SERVER_PORT=%q ANDROID_SERIAL=%q PATH=%q\n' \
    "$ANDROID_HOME" "$ANDROID_AVD_HOME" "$ANDROID_ADB_SERVER_PORT" "$ANDROID_SERIAL" "$PATH" ;;
  *) echo "用法：emu.sh up|down|env" >&2; exit 2 ;;
esac
