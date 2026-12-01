use super::*;
use crate::detail::Shell as _;
use cmd_wire::machines::deploy::{DeployInstallReq, DeployUninstallReq};

// 删远端会话文件经远端后端（`files-delete-session`，只收 sid）：「只收 sid · 落点由后端按 sid 找」的判据住后端。

/// 仅当交叉编译产物已放进 embedded-backends/（build.rs 置了 `embedded_backends` cfg）
/// 才编译/运行——证实内嵌真生效：Linux 两格取到 ELF 二进制 + build_id 非空。CI 无二进制时
/// 本测试被 cfg 掉，不误报。取字节口是 `byte_table::pick`（按 (OS, arch)）。
#[cfg(embedded_backends)]
#[test]
fn embedded_backend_binaries_present_and_valid() {
    use crate::byte_table::pick;
    use deploy_contract::key_of;
    for arch in ["x86_64", "aarch64"] {
        let key = key_of("Linux", arch).expect("表 A 认得这一格");
        let bin = pick(key).expect("内嵌二进制应存在");
        assert!(
            bin.build_id.is_some_and(|id| !id.is_empty()),
            "内嵌了字节却问不出身份：{:?}",
            bin.build_id
        );
        assert_eq!(
            bin.build_id,
            crate::byte_table::my_backend_id(),
            "这一槽的身份不是「我这一版」"
        );
        assert_eq!(&bin.bytes[..4], b"\x7fELF", "{arch} 应是 ELF");
        assert!(bin.bytes.len() > 100_000, "{arch} 体积应非平凡");
    }
    assert!(key_of("Linux", "riscv64").is_err(), "未知 arch → 表外");
}

/// ★★ 🔴 **内嵌那份的身份只许来自它自己的字节。**
///
/// # 它取代了什么，以及为什么不是「换个写法」
///
/// 今天身份**只有一条来路**：`build.rs` 从二进制字节里扫 `CC_MONITOR_BUILD_STAMP`。
/// 于是本条钉三件事：
///
/// 1. 每一槽的 `build_id` **只许**是 `my_backend_id()`（`build.rs` 从内嵌字节里扫出、几份彼此相等的那一个）
///    —— 出现字面量、或退回源码 id（老 `pick()` 那条「问不出就拿源码顶上」的路）都红；
/// 2. 字节出门前的自检住后端（`deploy::install`，照计划核那一格自报的身份）；
/// 3. 界标那两个字面量**不许**在本文件里出现第二份（闭集唯一住址在契约 crate）。
///
/// 顺带钉住 arch 那条跨文件契约的**另一半**：`build.rs` 期待的每个 arch，
/// `byte_table.rs` 里都必须真有一槽（漏一个 ⇒ 取字节口对它返回 `None`，
/// 远端自动部署对那个 arch **悄悄关闭** —— 与上一条判据守的是同一个事故形状的两端）。
#[test]
fn the_embedded_identity_comes_from_the_bytes_not_from_a_label() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let src = std::fs::read_to_string(root.join("src/deploy.rs")).expect("读不到 deploy.rs");
    let prod = guard_core::production_code(&src);
    // 两份 musl 的槽与它们的身份取值口搬进了 `byte_table.rs`（全仓唯一的取字节口）；
    //   ①④ 读那一份，③ 两份都读。
    let table_src =
        std::fs::read_to_string(root.join("src/byte_table.rs")).expect("读不到 byte_table.rs");
    let table = guard_core::production_code(&table_src);
    // 运行时拼，免得命中本条自己的说明文字。
    let field = format!("{}_id:", "build");
    let inits: Vec<&str> = table
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with(&field))
        .collect();
    assert_eq!(
        inits.len(),
        3,
        "生产段里找到 {} 处 `{field}` 取值（应当 3：X86 / ARM / 本机原生）—— \
             抽取器坏了或那几槽被改写了，本条会零命中地绿：{inits:?}",
        inits.len()
    );
    for l in &inits {
        assert_eq!(
            *l, "build_id: my_backend_id(),",
            "这一格的身份不是从**字节**来的：{l}\n\
                 ★ 只有 `my_backend_id()`（`build.rs` 从内嵌字节里扫出的 `BACKEND_EMBEDDED_ID`）是字节自报的；\n\
                 写字面量、或写一份 `.build_id` 旁文件再读它，是把标签换个地方抄（本条点名的失效方向）。"
        );
    }
    // ② 字节出门前的自检住后端（`deploy::install` 照计划核那一格自报的身份，判据 `install_tests` 那一条）。
    // ③ 界标闭集只有一个住址（契约 crate），这两份生产段只许经 `deploy_contract` 取。
    for mark in [deploy_contract::STAMP_OPEN, deploy_contract::STAMP_CLOSE] {
        assert!(
            !mark.is_empty(),
            "契约 crate 的界标是空串 —— 空界标会让身份自检恒答「问不出」⇒ 自动部署整个静默关闭"
        );
        for (name, code) in [("byte_table.rs", &table), ("deploy.rs", &prod)] {
            assert!(
                !code.contains(&format!("\"{mark}\"")),
                "{name} 生产段里出现了界标字面量 `{mark}` —— 闭集唯一住址在契约 crate\n\
                 （`deploy_contract::STAMP_OPEN` / `STAMP_CLOSE`），这里只许引那两个常量。"
            );
        }
    }

    // 跨文件契约的另一半：`build.rs` 期待的每个 arch，这里都要真有一份。
    let build_rs = std::fs::read_to_string(root.join("build.rs")).expect("读不到 build.rs");
    let arches: Vec<String> = build_rs
        .lines()
        .find_map(|l| {
            let rest = l.trim().strip_prefix("for arch in [")?;
            Some(
                rest.trim_end_matches(|c| c == '{' || c == ' ' || c == ']')
                    .split(',')
                    .map(|s| s.trim().trim_matches('"').to_string())
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>(),
            )
        })
        .unwrap_or_else(|| {
            panic!("`build.rs` 里找不到 `for arch in [...]` —— 与上一条判据同一个锚点，一起修")
        });
    assert!(
        arches.len() >= 2,
        "从 `build.rs` 只抠到 {} 个 arch",
        arches.len()
    );
    for arch in &arches {
        assert!(
            table.contains(&format!("\"/backend-{arch}\"")),
            "`build.rs` 会为 `{arch}` 把二进制拷进 `OUT_DIR/backend-{arch}`，\n\
                 而 `byte_table.rs` 生产段里没有对应的那一槽 ⇒ 取字节口对 (Linux, {arch}) 返回 `None`，\n\
                 **远端自动部署对这个 arch 悄悄关闭**（`build.rs` 那侧只 `cargo:warning=`，不会红）。\n\
                 与「发版流水线要为每个 arch 备料」那条守的是同一个事故形状的两端。"
        );
    }
}

/// ★★ **发版流水线必须为 `build.rs` 期待的每一个 arch 都备好料**。
///
/// # 缺一个 arch 的后果是**静默的**，而且已经出货过
///
/// `build.rs` 的 `embed_backends` 缺件时只 `cargo:warning=`（**不是 error**）：
///
/// > 缺少内嵌 backend {arch} —— 远端自动部署将关闭
///
/// 而它旁边的注释逐字记着这条路的历史：「原来这里**连 warn 都没有** —— 缺二进制就
/// 静默不置 cfg、取字节那一口返回 None、远端自动部署整个消失而无人知晓。
/// **那正是 v2.19–v2.22 那批安装包的事故形状**」。
///
/// 警告是**刻意**的（本机开发树本来就常常只有一个 arch —— 今天就是：
/// `embedded-backends/` 里只有 x86_64）。⇒ **保证「出货的那份两个 arch 都在」的，
/// 只剩 `release.yml` 一处**，而在本条之前没有任何判据读它那几行。
///
/// # 人群从 `build.rs` 派生
///
/// 不手写 `["x86_64", "aarch64"]`（隔壁 `embedded_backend_binaries_present_and_valid`
/// 就是手写的，而且它带 `#[cfg(embedded_backends)]` —— 本机缺一个 arch 时**整条不编译**，
/// 平时没人走）。这里读 `build.rs` 那个 `for arch in [...]`：**谁将来加第三个 arch，
/// 本条当天就会要求流水线跟上**。
#[test]
fn the_release_pipeline_stages_every_arch_that_build_rs_embeds() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let build_rs = std::fs::read_to_string(root.join("build.rs")).expect("读不到 build.rs");
    // ⚠ **只看非注释行**〔08-08 变异逼出来的〕：第一版读原文，于是把那行
    // `cargo zigbuild --target aarch64-…` **注释掉**，本条照样绿 —— 它命中的是
    // 那行注释自己。「判据看的是围栏，还是围栏的说明书」，本会话第三次。
    let rel = guard_core::strip_hash_comment_lines(
        // `root` 是 crate 根（`<repo>/src/frontend/shell`）⇒ 再爬**一级**
        // 只到 `<repo>/src`。仓根要爬两级，走唯一住址。
        &std::fs::read_to_string(
            guard_core::addr::repo_root().join(".github/workflows/release.yml"),
        )
        .expect("读不到 release.yml"),
    );

    // 人群：`embed_backends` 里那个 `for arch in [...]`。
    let arches: Vec<String> = build_rs
        .lines()
        .find_map(|l| {
            let t = l.trim();
            let rest = t.strip_prefix("for arch in [")?;
            Some(
                rest.trim_end_matches(|c| c == '{' || c == ' ' || c == ']')
                    .split(',')
                    .map(|s| s.trim().trim_matches('"').to_string())
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>(),
            )
        })
        .unwrap_or_else(|| {
            panic!("`build.rs` 里找不到 `for arch in [...]` —— 写法变了，本条会零命中地绿")
        });
    // 抽取器自检：抠不到就别拿一个空表去「全部通过」。
    assert!(
        arches.len() >= 2,
        "从 `build.rs` 只抠到 {} 个 arch（08-08 实测 2：x86_64 / aarch64）—— 抽取器坏了",
        arches.len()
    );
    assert!(
        rel.lines().count() >= 100,
        "`release.yml` 只剩 {} 行 —— 读法坏了或流水线被掏空",
        rel.lines().count()
    );

    // 交叉编译那一步只调 `re-embed.sh --build-only`：配方（编哪几个 target）只住那条命令的 `REEMBED_TARGETS`。
    assert!(
        rel.contains("run: bash tests/scripts/re-embed.sh --build-only"),
        "`release.yml` 里没有一步（非注释行）调 `bash tests/scripts/re-embed.sh --build-only` —— 交叉编译不经那条配方了"
    );
    let reembed =
        std::fs::read_to_string(guard_core::addr::repo_root().join("tests/scripts/re-embed.sh"))
            .expect("读不到 re-embed.sh");
    let targets: Vec<&str> = reembed
        .lines()
        .find_map(|l| l.strip_prefix("REEMBED_TARGETS=("))
        .expect("re-embed.sh 里抠不到 `REEMBED_TARGETS=(…)` —— 写法变了，本条会零命中")
        .trim_end()
        .trim_end_matches(')')
        .split_whitespace()
        .collect();

    for arch in &arches {
        let triple = format!("{arch}-unknown-linux-musl");
        assert!(
            targets.contains(&triple.as_str()),
            "re-embed.sh 的 REEMBED_TARGETS（{targets:?}）里没有 `{triple}` —— 没有为这个 arch 交叉编译，远端自动部署对它悄悄关闭"
        );
        for (needle, why) in [
            (
                format!("staged/cc-monitor-backend-{arch}"),
                "编了但没按 `build.rs` 期待的名字放进 staged/",
            ),
            // 🔴 这里原来还有第三条：`staged/cc-monitor-backend-<arch>.build_id`，
            //    理由逐字「少了旁挂的 .build_id 清单（没有它，运行时只能回退到会误拒正品的启发式）」。
            //    **那条清单没有了**（它是从源码常量抠出来的标签，不是指纹），身份从字节里扫。
            //    ⇒ 接替它的不是一条**按 arch** 的判据（校验那一步是 `foreach ($a in …)`，
            //      路径里带的是变量不是字面 arch，按 arch 去 grep 只会零命中地红），
            //      而是这个 arch 出现在那个 `foreach` 的清单里 ＋ 循环外那两条（见下）。
            (
                format!("\"{arch}\""),
                "这个 arch 不在校验那一步的 `foreach` 清单里 ⇒ 它的字节**没有人问过身份**",
            ),
        ] {
            assert!(
                rel.contains(&needle),
                "`release.yml` 里找不到 `{needle}` —— {why}。\n\
                     ★ 后果是**静默的**：`build.rs` 缺件时只 `cargo:warning=`（刻意如此，\n\
                     因为本机开发树常常只有一个 arch），于是**安装包照出，只是远端自动部署\n\
                     对这个 arch 悄悄关闭** —— v2.19–v2.22 那批安装包就是这个形状。\n\
                     ⚠ 人群是从 `build.rs` 的 `for arch in [...]` 派生的：要么让流水线跟上，\n\
                     要么先把那一行改掉（改它会逼你想清楚「不再支持这个 arch」这件事）。"
            );
        }
    }

    // ── 🔴 **流水线真的去问过那份字节** ─────────────────────
    //
    // 上面那条按 arch 的清单只买到「它在校验的名单里」；这两条买的是**校验本身还在**。
    // 两个锚各自不可替代：
    //   · `ReadAllBytes` —— 它**真的把那份二进制读进来了**（不是 stat、不是读旁边的谁）；
    //   · `const STAMP_OPEN` —— 界标是**从契约 crate 的源码抠的**，不是在 yml 里手抄一份
    //     （手抄那一份哪天与源码漂开，校验会以「假红」的形式提醒错人）。
    for (needle, why) in [
        (
            "ReadAllBytes",
            "校验那一步没有把二进制的字节读进来 —— 那它验的就不是这份字节，\
                 而是它旁边的某个文件（身份只许来自字节，治的就是这个）",
        ),
        (
            "const STAMP_OPEN",
            "身份戳的界标不是从契约 crate 的源码抠的 —— 手抄一份就多一个会漂的住址；\
                 漂开那天校验会红，而红的原因与真病无关",
        ),
    ] {
        assert!(
            rel.contains(needle),
            "`release.yml` 里找不到 `{needle}` —— {why}。\n\
                 ⚠ 后果与下面 `if-no-files-found` 那条同族：**静默** —— \n\
                 安装包照出，只是内嵌的那份没人问过它是谁。"
        );
    }

    // fail-closed 那一半：一个都没 stage 到时，上传步骤必须当场失败而不是传个空包。
    assert!(
        rel.contains("if-no-files-found: error"),
        "上传 `embedded-backends` 的那一步没有 `if-no-files-found: error` —— \n\
             staged/ 空了它会**成功地上传一个空 artifact**，下游 job 下载到空目录，\n\
             最后出的安装包不带任何内嵌后端。这正是本条要挡的那个事故的上游一环。"
    );
}

// ═══ 装那一趟整趟在本机常驻后端，本模块只交事实 ═══════════════════════
//
// 要求：「部署决策（该不该换 · 换成什么 · 身份判定）与那一趟装都在后端；monitor 只交字节文件的路径、收进度」。

/// 🔴 壳这一侧只把这一版带着的字节落成槽：装 · 卸由界面直接问本机常驻后端（`deploy-install` · `deploy-uninstall`，只交名字），
/// 本文件生产段里**零处**再做判定、碰那台（问那台 `uname` · 查表 A/B · 扫身份戳 · 判新旧 · 判落点 · 放字节 · 删残件）、
/// 零处有装 · 卸的命令或问后端的那一口；槽的目录与名字只经契约 crate（`SLOTS_DIR` · `Key::slot_name`），不自己拼。带正控。
#[test]
fn the_shell_only_places_the_carried_slots() {
    let prod =
        guard_core::production_code(include_str!("../../../src/frontend/shell/src/deploy.rs"));
    let forbidden = |code: &str| -> Vec<&'static str> {
        [
            "probe_key(",
            "choose(",
            "key_from_uname(",
            "judge(",
            "stamp_scan_cmd(",
            "interpret_stamp_scan(",
            "interpret_target_probe(",
            "identity_decision(",
            "identity_of_bytes(",
            "build_relation(",
            "fs.put(",
            "fs.mkdirs(",
            "fs.remove(",
            "tauri::command",
            "DeployInstallReq",
            "DeployUninstallReq",
            "deploy_remote_backend",
            "uninstall_remote_backend",
            ".ask(",
            "\"slots\"",
            "os.label()",
            "arch.label()",
        ]
        .into_iter()
        .filter(|f| code.contains(f))
        .collect()
    };
    assert_eq!(
        forbidden(&prod),
        Vec::<&str>::new(),
        "deploy.rs 又自己判起了部署 / 问起了后端 / 拼起了槽名 —— 那一趟住本机常驻后端，槽名住 `deploy_contract::Key`"
    );
    guard_core::find_pinned(&prod, ".slot_name()")
        .unwrap_or_else(|e| panic!("落槽不是恰好一处照 `Key::slot_name` 起名（{e}）"));
    guard_core::find_pinned(&prod, "deploy_contract::SLOTS_DIR")
        .unwrap_or_else(|e| panic!("槽目录不是恰好一处照 `SLOTS_DIR`（{e}）"));
    // 正控：每一种写法都认得出来。
    assert_eq!(
        forbidden("probe_key( choose( key_from_uname( judge( stamp_scan_cmd( interpret_stamp_scan( interpret_target_probe( identity_decision( identity_of_bytes( build_relation( fs.put( fs.mkdirs( fs.remove( tauri::command DeployInstallReq DeployUninstallReq deploy_remote_backend uninstall_remote_backend .ask( \"slots\" os.label() arch.label()").len(),
        22
    );
}

// `the_sftp_dependency_is_really_on_russh_sftp_three` 搬去了后端（`tests/backend/dial_sftp_tests.rs`）：
//   `russh-sftp` 出了界面清单（界面进程零 SFTP），今天只在 `src/backend/Cargo.toml` 里 —— 判据跟着依赖走，读后端那份清单与 lock。

/// 要求：「PATH 上放什么：后端二进制本身，名字叫 `ccm`；落点 `~/.cc-monitor/bin/ccm` —— 本机与远端同一个」。
/// 落点上放的是那一格后端字节本身（后端 `install_tests` 钉）；生产段里**零处**再造入口；落点常量与后端那一侧同源（`relay_route_core`）。
#[test]
fn the_landing_constant_is_the_backend_one_and_no_entry_is_made_here() {
    let prod =
        guard_core::production_code(include_str!("../../../src/frontend/shell/src/deploy.rs"));
    for gone in [
        "ccm_entry_shim",
        "put_ccm_entry",
        "CCM_CLI_REMOTE_PATH",
        "exec {} ccm",
    ] {
        assert!(!prod.contains(gone), "deploy.rs 又在造 ccm 入口了：{gone}");
    }
}

/// **界面那一侧对着真后端 ＋ 真 sshd**：装 · 卸经本机常驻后端（`deploy-install` · `deploy-uninstall`，只交名字；带着的那一格落在被测后端家目录的槽里）、
/// 传输是寻址本机的一条 `transfer-copy`，全程界面进程零 SSH。
///
/// 只由 `tests/evidence/sftp-loopback.py` 带 `SR1B_LOOPBACK`
/// （`{host,port,user,key_path,backend,home,rhome,up,dl_remote,dl_local}`）来跑；那台 sshd 的 sftp 起始目录是临时的 `rhome`，
/// 写不到真 home。买到：部署判定四形（缺 ⇒ 部署 · 装完 ⇒ 那台 sshd 上真扫出戳、跳过 · 截成 0 字节 ⇒ 重部署 ·
/// 无戳的文件 ⇒ 显式失败不覆盖；三行入口那种旧文件也一样）·
/// 卸载按钮删后端那一份 · 上传 / 下载各一条 `transfer-copy` 走完、落地逐字节对。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "要真 sshd ＋ 真后端二进制：由 tests/evidence/sftp-loopback.py 带环境变量来跑"]
async fn sr1b_loopback_deploy_and_transfer_through_the_resident_backend() {
    // 起真后端必经 shim：拿不到就停（排在一切 spawn 之前）。后端裸调的 tmux 经它强插 `-L`，只连得到私有那台。
    let shim = crate::local_backend_host::tests::demand_tmux_shim(
        "本条起真后端，它裸调的 tmux 要落在私有那台",
    );
    let _local = crate::inbound_client::local_origin_test_lock();
    let raw = std::env::var("SR1B_LOOPBACK").expect("没有 SR1B_LOOPBACK —— 这条只该由读数脚本来跑");
    let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let s = |k: &str| v[k].as_str().unwrap().to_string();
    let home = s("home");
    let rhome = s("rhome");
    // 那一台写进被测后端自己的机器表（它按名字现读；界面这一侧只交名字）。
    std::fs::create_dir_all(format!("{home}/.cc-monitor")).unwrap();
    std::fs::write(
        format!("{home}/.cc-monitor/machines.json"),
        serde_json::json!({"version": 1, "hosts": [{
            "label": "sr1b-loopback", "host": s("host"), "port": v["port"], "user": s("user"),
            "keyPath": s("key_path"), "addresses": [], "jump": "", "connect": true,
        }]})
        .to_string(),
    )
    .unwrap();
    let mut child = std::process::Command::new(s("backend"))
        .args(crate::local_backend::LOCAL_STREAM_ARGS) // 生产起本机流后端那一份起参（零参数是「起会话」）
        .env("HOME", &home)
        .env(
            "PATH",
            format!("{shim}:{}", std::env::var("PATH").unwrap_or_default()),
        )
        .env_remove("TMUX")
        .env_remove("TMUX_PANE")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("起不了后端");
    let (stdin, stdout) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
    // 断言红了也收掉那个后端：它继承着读数脚本接的输出管道，留着的话脚本等不到 EOF、整趟挂住。
    struct Reap(std::process::Child);
    impl Drop for Reap {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let _child = Reap(child);
    std::thread::spawn(move || {
        crate::local_backend::local_stdio_consumer(
            &crate::local_backend::StdioRoute::local(),
            stdin,
            stdout,
        )
    });
    // 落点是固定的 `~/.cc-monitor/bin/ccm`（SFTP 那一侧家目录相对；台架的 sshd 要把 shell 的 `HOME` 也设成 `rhome`，
    //   身份扫描那一发走 shell、读的是 `"$HOME"/.cc-monitor/bin/ccm`）。
    let backend_path = format!("{rhome}/{}", relay_route_core::BACKEND_LANDING_REL);
    let cfg = "sr1b-loopback".to_string();
    // ① 装那一趟整趟在本机常驻后端（`deploy-install`）：这一版「带着」的那一格就是台架那台的键、字节是被测的那份后端本身
    //   （它得真跑得起 `--place-self`），身份读它自己的戳。
    let me = std::fs::read(s("backend")).expect("读不到被测后端");
    let deploy_contract::RemoteIdentity::Stamp(_) = deploy_contract::identity_of_bytes(
        &me,
        deploy_contract::Marks {
            open: deploy_contract::STAMP_OPEN,
            close: deploy_contract::STAMP_CLOSE,
        },
    ) else {
        panic!("被测后端不说自己是哪一版");
    };
    // 被测后端照它家目录里的槽目录认带着哪一格：把被测的那份字节落成台架那台的那一格（同壳起来时落槽那一下）。
    let key = deploy_contract::Key::this_machine().expect("台架那台的键认不出");
    let (landing_dir, _) = relay_route_core::BACKEND_LANDING_REL
        .rsplit_once('/')
        .unwrap();
    let slots_at = format!("{home}/{landing_dir}/{}", deploy_contract::SLOTS_DIR);
    std::fs::create_dir_all(&slots_at).unwrap();
    std::fs::write(format!("{slots_at}/{}", key.slot_name()), &me).unwrap();
    let decide = || async {
        ask_backend(&DeployInstallReq {
            machine: cfg.clone(),
        })
        .await
        .map(|i| i.said)
    };
    // 做了哪一样只写在那一句里：照文案键认（装上了 · 已是这一版）。
    let did = |r: &Result<String, _>| match r {
        Ok(s) if copy_core::copy_matches("rsSftp.deploy.done", s) => "deploy",
        Ok(s) if copy_core::copy_matches("rsSftp.deploy.upToDate", s) => "skip",
        _ => "other",
    };
    let uninstall = || async {
        ask_backend(&DeployUninstallReq {
            machine: cfg.clone(),
        })
        .await
        .map(|u| u.said)
    };
    // 「落点上是一份不说自己是哪一版的东西」那一句照文案表现拼（原话改了这里跟着走，不抄字面量）。
    let unstamped = copy_core::copy_text(
        "rsSftp.identity.unstamped",
        &[
            ("machine", cfg.as_str()),
            (
                "path",
                format!("~/{}", relay_route_core::BACKEND_LANDING_REL).as_str(),
            ),
            (
                "handsOff",
                &*copy_core::copy_text("rsSftp.identity.handsOff", &[]),
            ),
        ],
    );
    // 读数脚本 ② 在这个落点上留下了一份 3 MB 的随机字节（没有身份戳）⇒ 那台 sshd 上真扫一次：
    //   显式失败、一个字节都不写（盘上那份原样）；出路是机器页「卸载后端」—— 这里就用那颗按钮的真命令删掉它。
    let leftover = std::fs::read(&backend_path).expect("读数脚本 ② 留下的那份不在 —— 台架变了");
    let d_pre = decide().await;
    assert!(
        matches!(&d_pre, Err(e) if e.said == unstamped),
        "无戳的旧文件 ⇒ 该显式失败：{d_pre:?}"
    );
    assert_eq!(
        std::fs::read(&backend_path).unwrap(),
        leftover,
        "判定之后盘上那份变了"
    );
    let msg = uninstall().await.expect("卸载（出路）");
    assert!(msg.starts_with("已删除 ~/.cc-monitor/bin/ccm"), "{msg}");
    let d1 = decide().await;
    assert_eq!(did(&d1), "deploy", "落点缺 ⇒ 该装：{d1:?}");
    assert_eq!(
        std::fs::read(&backend_path).unwrap(),
        me,
        "盘上那份不是送去的字节"
    );
    let d2 = decide().await;
    assert_eq!(
        did(&d2),
        "skip",
        "装完 ⇒ 该跳过（那台上那份的戳没被扫出来就不会是这一句）：{d2:?}"
    );
    std::fs::write(&backend_path, b"").unwrap();
    let d0 = decide().await;
    assert_eq!(did(&d0), "deploy", "截成 0 字节 ⇒ 该重装：{d0:?}");
    // 落点上是一份不说自己是谁的东西 ⇒ 显式失败、不覆盖（盘上那份原样）。
    std::fs::write(&backend_path, b"#!/bin/sh\necho not ours\n").unwrap();
    let d3 = decide().await;
    assert!(
        matches!(&d3, Err(e) if e.said == unstamped),
        "无戳的文件 ⇒ 该显式失败：{d3:?}"
    );
    std::fs::write(&backend_path, &me).unwrap();
    // ④ 卸载（同那颗按钮的本体）：传一份暂存件、由它删后端那一份
    let msg = uninstall().await.expect("卸载");
    assert!(msg.starts_with("已删除 ~/.cc-monitor/bin/ccm"), "{msg}");
    assert!(!std::path::Path::new(&backend_path).exists());
    // ⑤ 上传：寻址本机的一条 `transfer-copy`（本机 → 那台的 `rhome`），落地那份逐字节等于本机那份
    let up = s("up");
    let done = |r: &cmd_wire::files::batch::BatchReply| {
        r.outcomes
            .iter()
            .all(|o| o.state == cmd_wire::files::batch::ItemState::Done)
    };
    let one = |path: &str, name: Option<&str>| cmd_wire::files::transfer::CopyFrom {
        path: cmd_wire::files::WirePath::from(path),
        name: name.map(cmd_wire::files::WirePath::from),
    };
    let r = ask_backend(&cmd_wire::files::transfer::TransferCopyReq {
        from: cmd_wire::Machine::local(),
        to: cmd_wire::Machine::named(cfg.clone()),
        items: vec![one(&up, None)],
        to_dir: cmd_wire::files::WirePath::from(rhome.as_str()),
        on_exists: Some(cmd_wire::files::batch::OnExists::Overwrite),
        decide: None,
        ticket: None,
    })
    .await
    .expect("上传");
    assert!(done(&r), "{r:?}");
    let name = std::path::Path::new(&up)
        .file_name()
        .unwrap()
        .to_string_lossy();
    assert!(
        std::fs::read(format!("{rhome}/{name}")).unwrap() == std::fs::read(&up).unwrap(),
        "上传落地的字节不对"
    );
    // ⑥ 下载：同一条，那台 → 本机
    let dl_local = s("dl_local");
    let dl = std::path::Path::new(&dl_local);
    let r = ask_backend(&cmd_wire::files::transfer::TransferCopyReq {
        from: cmd_wire::Machine::named(cfg.clone()),
        to: cmd_wire::Machine::local(),
        items: vec![one(
            &s("dl_remote"),
            dl.file_name().and_then(|n| n.to_str()),
        )],
        to_dir: cmd_wire::files::WirePath::from(dl.parent().unwrap().to_string_lossy().as_ref()),
        on_exists: Some(cmd_wire::files::batch::OnExists::Overwrite),
        decide: None,
        ticket: None,
    })
    .await
    .expect("下载");
    assert!(done(&r), "{r:?}");
    assert!(
        std::fs::read(&dl_local).unwrap() == std::fs::read(s("dl_remote")).unwrap(),
        "下载落地的字节不对"
    );
    println!("SR1B-LOOPBACK-MONITOR ok");
}

// ═══ 自动部署不再静默 ═══════════════════════════════════════════════════
//
// 自动装那一趟住本机后端那几条常驻流（`control/feeds.rs`）：每一步与收尾记进那台的机器状态成品（`deploy_plan::answer_install`），
// 界面照成品画 —— 壳这一侧没有自动装、也就没有要发的那一句（`remote-health` 的 `deploy` 那一格随之删了）。

/// 台架问被测的本机常驻后端一条装 / 卸（同界面经通道问 `<local>` 那两条）：失败交那一份原样。
async fn ask_backend<C: cmd_wire::Call>(req: &C) -> Result<C::Reply, cmd_wire::failed::Failed> {
    let cmd = C::NAME;
    let client = crate::inbound_client::local_backend_accepting(cmd)
        .await
        .map_err(|said| Said::from(said).named(cmd))?;
    let deadline = tokio::time::Instant::now() + guard_core::wall::CEILING;
    let got = client.ask(None, req, None, deadline).await.map_err(|e| {
        use crate::backend_route::route_call_error;
        let said = route_call_error(&e, &copy_core::local_machine(), |_code, message| {
            message.to_string()
        });
        crate::detail::of_call(said, cmd, &e)
    })?;
    got.map_err(|e| Said::with_raw(e.to_string(), e).named(cmd))
}

/// 🔴 **A1：别名块的真相不住 `deploy.rs`**（
/// 「别名块真相从 `sftp.rs` 搬到别名域；`sftp.rs` 已不做 SFTP」；「渲染 · 读回 · 启动文件归方言，
/// 写入 … 那台机器后端的文件管理那一面」—— 部署那一族管不着别名块）。
///
/// 两向：那 6 个符号的**定义**与两条别名块命令在 `deploy.rs` 生产段里**零命中**；正控：同一把尺子
/// （`find_pinned`：恰好一处 ＋ 两侧边界）量 `profile_installer.rs`，8 个全量得出。
/// 人群会怎么长：别的路往 `deploy.rs` 加一个别名块相关的定义 ⇒ 这里不红（名单是这 8 个）——
/// 它钉的是「这几样搬走了、没搬回来」，不是「`deploy.rs` 里没有任何与 rc 有关的东西」。
#[test]
fn the_alias_block_truth_no_longer_lives_in_sftp() {
    let sftp =
        guard_core::production_code(include_str!("../../../src/frontend/shell/src/deploy.rs"));
    // 别名块的真相再搬一次：进了那台后端（`src/backend/control/sessions/launch/aliases/block.rs`）。
    let alias_home = guard_core::production_code(include_str!(
        "../../../src/backend/control/sessions/launch/aliases/block.rs"
    ));
    let defs = [
        "pub(crate) const CCM_PROFILE_BEGIN: &str",
        "pub(crate) const CCM_PROFILE_END: &str",
        "pub(crate) const CCM_WRAPPER_SNIPPET: &str",
        "pub(crate) fn merge_profile_block(",
        "pub(crate) fn strip_profile_block(",
        // 远端装 / 卸那两条命令删了（并进 `aliases_block_*`），名单 8 → 6。
        // 别名块不再定义别名（`cc` / `cct` / `cca` 进了清单）⇒ 「块里定义了哪几个名字」那个函数删了，6 → 5。
    ];
    let stayed: Vec<&str> = defs.iter().copied().filter(|d| sftp.contains(d)).collect();
    assert!(
        stayed.is_empty(),
        "别名块的真相又住回 `deploy.rs` 了：{stayed:?} —— 那份文件只管部署"
    );
    for d in defs {
        guard_core::find_pinned(&alias_home, d).unwrap_or_else(|e| {
            panic!("正控：`control/sessions/launch/aliases/block.rs` 里量不出 `{d}`（{e}）—— 这把尺子是瞎的")
        });
    }
}
