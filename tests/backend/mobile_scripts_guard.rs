//! 手机那几份脚本在开发调度的作业里跑得起来：录 baseline profile（`src/mobile/scripts/baseline-profile.sh`）
//! 经调度派到有 `kvm` · `android` 能力的编译机上跑，那边的工具链是环境声明给的、没有用户 systemd 的总线、树里不带 node_modules。
//! 这里拿假的工具链 · adb · npm · gradlew 在临时目录里跑那几份脚本，钉三件事：
//! - `env.sh` 照外面给的 `JAVA_HOME` · `ANDROID_HOME`（或 `ANDROID_SDK_ROOT`）认工具链，SDK 旁边的 avdmanager 补进 PATH；
//! - 模拟器台架 `tests/mobile-smoke/emu.sh` 在作业里不经 `systemd-run --user` · `setsid` 出去，`down` 照端口停掉残留的 qemu；
//! - 录 profile 的入口先装好仓根的 node_modules 再跑 gradle。

#[cfg(all(test, unix))]
mod tests {
    use std::path::{Path, PathBuf};
    use std::process::{Command, Output};

    fn root() -> PathBuf {
        guard_core::addr::repo_root()
    }

    /// 那个进程收到过 SIGTERM：已经死了（僵尸、还没被收）或 SIGTERM 还挂在待处理里（`/proc/<pid>/status` 的 SigPnd · ShdPnd）。
    fn got_term(pid: u32) -> bool {
        let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
        status.lines().any(|l| {
            if let Some(s) = l.strip_prefix("State:") {
                return s.trim_start().starts_with('Z');
            }
            let pending = l
                .strip_prefix("SigPnd:")
                .or_else(|| l.strip_prefix("ShdPnd:"));
            pending
                .and_then(|v| u64::from_str_radix(v.trim(), 16).ok())
                .is_some_and(|v| v & (1 << 14) != 0)
        })
    }

    /// 手机工具链：没给 `CCM_ANDROID_DEV`、外面已给了 `JAVA_HOME` 与 `ANDROID_HOME`（或只 `ANDROID_SDK_ROOT`）⇒ `env.sh` 照它们用，
    /// 不再去探家目录下的 `android-dev`（开发调度的作业照环境声明给的就是这几格；跟快检手机那一段同一条）；
    /// `GRADLE_USER_HOME` 给了就留着。SDK 里没有 `cmdline-tools/latest`、旁边有 `cmdline-tools/bin/avdmanager`（调度装的那一形）
    /// ⇒ 那一格进 PATH，`AVDMANAGER_OPTS` 把 avdmanager 的 SDK 根指回 `ANDROID_HOME`；SDK 里有 `latest` 的不给。
    #[test]
    fn the_mobile_env_takes_the_toolchain_it_was_given() {
        let d = test_home::scratch("menv");
        let script = root().join("src/mobile/scripts/env.sh");
        let jdk = d.join("jdk");
        let sdk = d.join("item/sdk");
        let side_tools = d.join("item/cmdline-tools/bin");
        for dir in [
            jdk.join("bin"),
            sdk.clone(),
            side_tools.clone(),
            d.join("home"),
        ] {
            std::fs::create_dir_all(dir).unwrap();
        }
        test_home::write_exe(&jdk.join("bin/java"), "#!/bin/sh\nexit 0\n");
        test_home::write_exe(&side_tools.join("avdmanager"), "#!/bin/sh\nexit 0\n");
        let show = r#". "$1" >/dev/null; echo "rc=$?"; for k in JAVA_HOME ANDROID_HOME ANDROID_SDK_ROOT GRADLE_USER_HOME AVDMANAGER_OPTS PATH; do eval "echo $k=\${$k-}"; done"#;
        let run = |vars: &[(&str, &Path)]| -> String {
            let mut c = Command::new("bash");
            c.env_clear()
                .env("PATH", "/usr/bin:/bin")
                .env("HOME", d.join("home"))
                .args(["-c", show, "x"])
                .arg(&script);
            for (k, v) in vars {
                c.env(k, v);
            }
            let out = c.output().unwrap();
            String::from_utf8_lossy(&out.stdout).into_owned()
        };
        let line = |said: &str, k: &str| -> String {
            said.lines()
                .find_map(|l| l.strip_prefix(&format!("{k}=")))
                .unwrap_or_default()
                .to_string()
        };
        let gh = d.join("gh");
        for given in [
            vec![
                ("JAVA_HOME", jdk.as_path()),
                ("ANDROID_HOME", sdk.as_path()),
                ("GRADLE_USER_HOME", gh.as_path()),
            ],
            vec![
                ("JAVA_HOME", jdk.as_path()),
                ("ANDROID_SDK_ROOT", sdk.as_path()),
                ("GRADLE_USER_HOME", gh.as_path()),
            ],
        ] {
            let said = run(&given);
            assert_eq!(
                line(&said, "rc"),
                "0",
                "{given:?}：给了工具链却没认：{said}"
            );
            assert_eq!(
                line(&said, "JAVA_HOME"),
                jdk.display().to_string(),
                "{said}"
            );
            assert_eq!(
                line(&said, "ANDROID_HOME"),
                sdk.display().to_string(),
                "{said}"
            );
            assert_eq!(
                line(&said, "ANDROID_SDK_ROOT"),
                sdk.display().to_string(),
                "{said}"
            );
            assert_eq!(
                line(&said, "GRADLE_USER_HOME"),
                gh.display().to_string(),
                "{said}"
            );
            let path = line(&said, "PATH");
            assert!(
                path.split(':')
                    .any(|p| p == side_tools.display().to_string()),
                "{given:?}：SDK 旁边的 avdmanager 没进 PATH：{path}"
            );
            assert_eq!(
                line(&said, "AVDMANAGER_OPTS"),
                format!(
                    "-Dcom.android.sdkmanager.toolsdir={}/cmdline-tools/latest",
                    sdk.display()
                ),
                "{said}"
            );
        }
        std::fs::create_dir_all(sdk.join("cmdline-tools/latest/bin")).unwrap();
        let said = run(&[("JAVA_HOME", &jdk), ("ANDROID_HOME", &sdk)]);
        assert_eq!(line(&said, "rc"), "0", "{said}");
        assert_eq!(
            line(&said, "AVDMANAGER_OPTS"),
            "",
            "SDK 里有 latest 的不该改 avdmanager 的根：{said}"
        );
        let said = run(&[("JAVA_HOME", &jdk), ("ANDROID_HOME", &d.join("nope"))]);
        assert_eq!(
            line(&said, "rc"),
            "1",
            "给的 SDK 不在、家里也没有 ⇒ 该报错返回：{said}"
        );
        let nope = d.join("nope");
        assert_eq!(
            line(&said, "ANDROID_HOME"),
            nope.display().to_string(),
            "报错返回却改了环境：{said}"
        );
        assert_eq!(
            line(&said, "ANDROID_SDK_ROOT"),
            "",
            "报错返回却改了环境：{said}"
        );
        assert_eq!(
            line(&said, "PATH"),
            "/usr/bin:/bin",
            "报错返回却改了环境：{said}"
        );
        // 给了却不可用 ⇒ 照旧去探家目录下的根，整套换成那个根（连 GRADLE_USER_HOME）。
        let home_root = d.join("home/android-dev");
        std::fs::create_dir_all(home_root.join("jdk/bin")).unwrap();
        std::fs::create_dir_all(home_root.join("sdk")).unwrap();
        test_home::write_exe(&home_root.join("jdk/bin/java"), "#!/bin/sh\nexit 0\n");
        let said = run(&[
            ("JAVA_HOME", &d.join("nojdk")),
            ("ANDROID_HOME", &sdk),
            ("GRADLE_USER_HOME", &gh),
        ]);
        assert_eq!(line(&said, "rc"), "0", "{said}");
        assert_eq!(
            line(&said, "ANDROID_HOME"),
            home_root.join("sdk").display().to_string(),
            "{said}"
        );
        assert_eq!(
            line(&said, "GRADLE_USER_HOME"),
            home_root.join("gradle-home").display().to_string(),
            "{said}"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 模拟器台架在开发调度的作业里（环境有 `DEVSCHED_JOB`）：作业里没有用户 systemd 的总线，模拟器不经 `systemd-run --user`、
    /// 也不 `setsid` 出去，就留在作业那一组里（内存记在这一趟的申请上，作业停了它跟着停）；不在作业里照旧进自己封了内存的 scope。
    /// `down` 照模拟器端口把还活着的 qemu 停掉（关不掉的那一台不留在编译机上）。拿假的工具链 · adb · systemd-run 在临时目录里跑。
    #[test]
    fn the_emulator_rig_stays_inside_a_devsched_job() {
        let d = test_home::scratch("emu-job");
        let rig = d.join("tests/mobile-smoke");
        let bin = d.join("bin");
        let sdk = d.join("sdk");
        for dir in [
            rig.clone(),
            d.join("src/mobile/scripts"),
            bin.clone(),
            sdk.join("emulator"),
        ] {
            std::fs::create_dir_all(dir).unwrap();
        }
        std::fs::write(
            rig.join("emu.sh"),
            std::fs::read(root().join("tests/mobile-smoke/emu.sh")).unwrap(),
        )
        .unwrap();
        let log = d.join("calls");
        let l = log.display();
        std::fs::write(
            d.join("src/mobile/scripts/env.sh"),
            format!("export ANDROID_HOME='{}'\n", sdk.display()),
        )
        .unwrap();
        test_home::write_exe(
            &sdk.join("emulator/emulator"),
            &format!("#!/bin/sh\necho \"emulator $*\" >> '{l}'\n"),
        );
        // 开机完 ＝ 模拟器真被起过（照事件，不照钟点）。
        test_home::write_exe(
            &bin.join("adb"),
            &format!(
                "#!/bin/sh\ncase \"$*\" in *get-state*) exit 1 ;; *getprop*) grep -q '^emulator ' '{l}' && echo 1 ;; esac\nexit 0\n"
            ),
        );
        // 照真的 avdmanager 读完标准输入再退：台架 `echo no | avdmanager …` 在 pipefail 下，不读就退的那一形让 echo 吃 SIGPIPE、
        // 整条管道算失败、`set -e` 悄悄退出（stderr 一个字没有）—— 谁先谁后看机器，换一台 runner 就稳定红。
        test_home::write_exe(
            &bin.join("avdmanager"),
            "#!/bin/sh\ncat >/dev/null\nexit 0\n",
        );
        for wrap in ["systemd-run", "setsid"] {
            test_home::write_exe(
                &bin.join(wrap),
                &format!(
                    "#!/bin/sh\necho \"{wrap} $*\" >> '{l}'\nwhile [ $# -gt 0 ] && [ \"$1\" != -- ] && [ \"$1\" != emulator ] && [ \"$1\" != systemd-run ]; do shift; done\n[ \"$1\" = -- ] && shift\nexec \"$@\"\n"
                ),
            );
        }
        let path = format!(
            "{}:{}",
            bin.display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let run = |mode: &str, job: bool| -> (Output, String) {
            let _ = std::fs::remove_file(&log);
            let mut c = Command::new("bash");
            c.arg(rig.join("emu.sh"))
                .arg(mode)
                .current_dir(&d)
                .env("PATH", &path)
                .env("CCM_SMOKE_BOX", d.join("box"))
                .env("CCM_SMOKE_ADB_PORT", "5203")
                .env("CCM_SMOKE_EMU_PORT", "5794")
                .env_remove("DEVSCHED_JOB");
            if job {
                c.env("DEVSCHED_JOB", "1");
            }
            let out = c.output().unwrap();
            (out, std::fs::read_to_string(&log).unwrap_or_default())
        };
        let (out, calls) = run("up", true);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        // 调用记录一行一次调用，整行比。
        let emu = "emulator -avd smoke -port 5794 -no-window -no-audio -no-boot-anim -no-snapshot -gpu swiftshader_indirect -accel on -memory 4096";
        let scoped = format!("systemd-run --user --scope --quiet -p MemoryMax=10G -- {emu}");
        assert_eq!(
            calls.lines().collect::<Vec<_>>(),
            [emu],
            "作业里模拟器直接起，不经 systemd-run · setsid 出去：{calls}"
        );
        let (out, calls) = run("up", false);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            calls.lines().collect::<Vec<_>>(),
            [format!("setsid {scoped}").as_str(), scoped.as_str(), emu],
            "不在作业里该照旧进自己封了内存的 scope：{calls}"
        );
        // down：一台照端口认得出的 qemu 还活着 ⇒ 停掉；别的端口的那一台不碰。
        // 假 qemu：命令行带着 `qemu-system-x86_64 … -port <口>`，SIGTERM 照默认处置、一到就死。
        let qemu = bin.join("qemu-system-x86_64");
        let fake = |port: &str| {
            Command::new("python3")
                .args(["-c", "import time; time.sleep(600)"])
                .arg(&qemu)
                .args(["-avd", "smoke", "-port", port])
                .spawn()
                .unwrap()
        };
        let mut mine = fake("5794");
        let mut other = fake("57940");
        let (out, _) = run("down", true);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        // 照事件判、不等钟点：down 退出之前信号已经送到 ⇒ 那一台此刻要么已死（僵尸），要么 SIGTERM 还挂着没处理。
        let mine_hit = got_term(mine.id());
        let other_hit = got_term(other.id());
        for c in [&mut mine, &mut other] {
            let _ = c.kill();
            let _ = c.wait();
        }
        assert!(mine_hit, "down 之后那一台 qemu 该被停掉");
        assert!(!other_hit, "down 停了别的端口的 qemu");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 录 profile 的入口：仓根的 node_modules 没装好（送去编译机的树不带它；app 包要里面的 noVNC）⇒ 先经
    /// `tests/scripts/node-modules-ready.sh` 装上再跑 gradle；装好了的不重装；装不成就停、不跑 gradle。拿假的 npm · gradlew · adb 在临时目录里跑。
    #[test]
    fn the_baseline_profile_entry_installs_node_modules_first() {
        let run = |state: &str| -> (bool, String) {
            let d = test_home::scratch(&format!("bp-{state}"));
            let scripts = d.join("src/mobile/scripts");
            let bin = d.join("bin");
            for dir in [scripts.clone(), bin.clone(), d.join("tests/scripts")] {
                std::fs::create_dir_all(dir).unwrap();
            }
            for rel in [
                "src/mobile/scripts/baseline-profile.sh",
                "tests/scripts/node-modules-ready.sh",
            ] {
                std::fs::write(d.join(rel), std::fs::read(root().join(rel)).unwrap()).unwrap();
            }
            std::fs::write(scripts.join("env.sh"), ":\n").unwrap();
            std::fs::write(d.join("package-lock.json"), "{}\n").unwrap();
            if state == "ready" {
                std::fs::create_dir_all(d.join("node_modules")).unwrap();
                std::fs::write(d.join("node_modules/.package-lock.json"), "{}\n").unwrap();
            }
            let log = d.join("calls");
            let l = log.display();
            let npm_rc = if state == "broken" { 1 } else { 0 };
            test_home::write_exe(
                &bin.join("npm"),
                &format!("#!/bin/sh\necho \"npm $1 @ $PWD\" >> '{l}'\nexit {npm_rc}\n"),
            );
            test_home::write_exe(&bin.join("adb"), "#!/bin/sh\necho 0\n");
            test_home::write_exe(
                &d.join("src/mobile/gradlew"),
                &format!("#!/bin/sh\necho \"gradlew $*\" >> '{l}'\n"),
            );
            let out = Command::new("bash")
                .arg(scripts.join("baseline-profile.sh"))
                .arg("gen")
                .current_dir(&d)
                .env(
                    "PATH",
                    format!(
                        "{}:{}",
                        bin.display(),
                        std::env::var("PATH").unwrap_or_default()
                    ),
                )
                .env("CCM_BP_DEVICE", "1")
                .output()
                .unwrap();
            let calls = std::fs::read_to_string(&log).unwrap_or_default();
            let calls = calls.replace(&d.display().to_string(), "<root>");
            let _ = std::fs::remove_dir_all(&d);
            (out.status.success(), calls)
        };
        // 每一行整行比（调用记录就是这几行，不拿子串去认）。
        let npm = "npm ci @ <root>";
        let gradle = "gradlew --no-daemon --console=plain :app:generateBaselineProfile -x :baselineprofile:collectNonMinifiedReleaseBaselineProfile";
        let (ok, calls) = run("missing");
        assert!(ok, "{calls}");
        assert_eq!(
            calls.lines().collect::<Vec<_>>(),
            [npm, gradle],
            "没装好该先在仓根 npm ci、再跑 gradle：{calls}"
        );
        let (ok, calls) = run("ready");
        assert!(ok, "{calls}");
        assert_eq!(
            calls.lines().collect::<Vec<_>>(),
            [gradle],
            "装好了不该重装：{calls}"
        );
        let (ok, calls) = run("broken");
        assert!(!ok, "npm ci 没成该停：{calls}");
        assert_eq!(
            calls.lines().collect::<Vec<_>>(),
            [npm],
            "npm ci 没成还跑了 gradle：{calls}"
        );
    }
}
