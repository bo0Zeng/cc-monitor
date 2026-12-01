//! `stream/claim.rs::claim_then_log`：先抢门牌（`<家>/run/` 的独占锁 ＋ 套接字），抢到了才接 stderr 落盘。
//! 要求：已有常驻后端时，抢不到锁的后起者不碰那两份日志（原先它一起来就把在跑那一个的日志滚走，再来一个就删掉），
//! 也不碰在跑那一个的套接字；沙箱跑却要占本账号真家目录里的门牌 ⇒ 不起（10-08 一路台架漏清环境，改写过真家里的门牌）。

use super::*;

/// 写句柄：两个根照这份注入的环境推（同 `Own::issue` 照进程环境推的那两步）。
fn own_of(env: &dyn Fn(&str) -> Option<String>) -> crate::platform::Own {
    crate::platform::Own::issue_with(env)
}

/// 攥锁的子进程那一半：只由 [`Holder::hold`] 起（标记变量带着门牌目录）。
const HOLDER_MARK: &str = "CCM_CLAIM_HOLDER_DIR";
/// 子进程攥上锁之后印的那一句。
const HELD: &str = "ccm-claim-holder: held";

#[test]
#[ignore = "只由 a_late_starter_that_cannot_claim_never_touches_the_log_or_the_socket 在子进程里起"]
fn claim_holder() {
    let Some(dir) = std::env::var_os(HOLDER_MARK) else {
        return;
    };
    let _held = own_chan::try_hold(std::path::Path::new(&dir))
        .expect("锁")
        .expect("拿到");
    // libtest 带 `--nocapture` 时先印「test <名> ... 」不换行，这一句接在它后面 ⇒ 那一头按「含」认。
    println!("{HELD}");
    // 攥到 stdin 关上为止。
    std::io::Read::read_to_end(&mut std::io::stdin(), &mut Vec::new()).expect("读 stdin");
}

/// 「已在跑的那一个」：另一个进程攥着门牌锁。本进程不开那把锁的描述 ⇒ 同一进程里别的判据 fork 带不走它；
/// 放锁 ＝ 关它的 stdin、等它退出（退了锁一定放了）。
struct Holder {
    child: std::process::Child,
    /// 它的 stdout 读到「攥上了」为止；余下的放锁时读完（早关了它收尾那几行会写进断掉的管道）。
    out: std::io::BufReader<std::process::ChildStdout>,
}

impl Holder {
    /// 起子进程攥锁，等它说攥上了才回。
    fn hold(dir: &std::path::Path) -> Holder {
        use std::io::{BufRead as _, Read as _};
        let mut child = std::process::Command::new(std::env::current_exe().expect("测试二进制"))
            .args([
                "stream::claim::tests::claim_holder",
                "--exact",
                "--ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(HOLDER_MARK, dir)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .expect("起攥锁的子进程");
        let mut out = std::io::BufReader::new(child.stdout.take().expect("子进程 stdout"));
        let held = out
            .by_ref()
            .lines()
            .any(|l| l.is_ok_and(|l| l.contains(HELD)));
        assert!(held, "攥锁的子进程没说攥上就退了");
        Holder { child, out }
    }

    /// 放锁：关 stdin、读完它的输出、等它退出。
    fn release(mut self) {
        drop(self.child.stdin.take());
        std::io::Read::read_to_end(&mut self.out, &mut Vec::new()).expect("读完子进程输出");
        let st = self.child.wait().expect("等攥锁的子进程");
        assert!(st.success(), "攥锁的子进程没好好退：{st}");
    }
}

/// 锁被攥着 ⇒ 交回「已有人在听」、日志一下都没接、套接字文件原样；配置不成立 ⇒ 也不接；
/// 正控：锁放了 ⇒ 抢到、接了、套接字在听；不走常驻的那条载体不用抢 ⇒ 接。
#[tokio::test]
async fn a_late_starter_that_cannot_claim_never_touches_the_log_or_the_socket() {
    let home = test_home::scratch("late");
    let data = home.join("data");
    let data_s = data.to_string_lossy().into_owned();
    let home_s = home.to_string_lossy().into_owned();
    let env = |k: &str| match k {
        crate::platform::child_env::RESIDENT => Some("1".to_string()),
        relay_route_core::DATA_DIR_ENV => Some(data_s.clone()),
        "HOME" => Some(home_s.clone()),
        _ => None,
    };
    let installs = std::cell::Cell::new(0);
    let install = || {
        installs.set(installs.get() + 1);
        stderr_log::Installed::NotAsked
    };

    // 在跑的那一个：攥着锁（在另一个进程里）、套接字文件在。
    let dir = relay_route_core::listen_dir_for(&data);
    std::fs::create_dir_all(&dir).expect("门牌目录");
    let sock = relay_route_core::listen_socket_for(&data);
    std::fs::write(&sock, "在跑那一个的").expect("占位");
    let held = Holder::hold(&dir);

    let got = claim_then_log(&own_of(&env), &env, None, install).await;
    assert_eq!(got.err(), Some(listen::EXIT_ADDR_IN_USE));
    assert_eq!(
        installs.get(),
        0,
        "抢不到锁的后起者接了日志（会把在跑那一个的滚走）"
    );
    assert_eq!(
        std::fs::read_to_string(&sock).ok().as_deref(),
        Some("在跑那一个的"),
        "抢不到锁的后起者动了在跑那一个的套接字"
    );

    let bad = |k: &str| (k == crate::platform::child_env::RESIDENT).then(|| "yes".to_string());
    assert_eq!(
        claim_then_log(&own_of(&bad), &bad, None, install)
            .await
            .err(),
        Some(listen::EXIT_BAD_LISTEN_CONFIG)
    );
    assert_eq!(installs.get(), 0, "常驻配置不成立也接了日志");

    held.release();
    let (listening, _) = claim_then_log(&own_of(&env), &env, None, install)
        .await
        .expect("锁放了却没抢到");
    assert!(listening.is_some(), "该在听");
    assert!(own_chan::connect_blocking(&sock).is_ok(), "抢到了却没在听");
    assert_eq!(installs.get(), 1);
    drop(listening);
    // 门牌目录由常驻后端建、建的那一下就只给本人（上面那个是夹具先建的，这里换一个空家看）。
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let fresh = home.join("fresh");
        let fresh_s = fresh.to_string_lossy().into_owned();
        let env2 = |k: &str| match k {
            crate::platform::child_env::RESIDENT => Some("1".to_string()),
            relay_route_core::DATA_DIR_ENV => Some(fresh_s.clone()),
            "HOME" => Some(home_s.clone()),
            _ => None,
        };
        let (l2, _) = claim_then_log(&own_of(&env2), &env2, None, || {
            stderr_log::Installed::NotAsked
        })
        .await
        .expect("空家里没抢到");
        let run = relay_route_core::listen_dir_for(&fresh);
        let mode = std::fs::metadata(&run).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700, "门牌目录不是只给本人");
        drop(l2);
    }
    let (listening, _) = claim_then_log(&own_of(&|_| None), &|_| None, None, install)
        .await
        .expect("stdio 那条");
    assert!(listening.is_none());
    assert_eq!(installs.get(), 2);
    let _ = std::fs::remove_dir_all(&home);
}

/// 〔台架防真家〕沙箱跑（`CCM_SANDBOX=1`，或 `$HOME` 不是账号真家目录）却要占真家里的门牌 ⇒ 拒绝起、日志不接、真家里一个字节不写；
/// 正控：同样的沙箱跑，家在沙箱里 ⇒ 起。真家目录这里用夹具目录扮（`account_home` 是入参）。
#[tokio::test]
async fn a_sandboxed_start_refuses_the_real_home() {
    let real = test_home::scratch("real");
    let fake_home = test_home::scratch("fake");
    let real_s = real.to_string_lossy().into_owned();
    let fake_s = fake_home.to_string_lossy().into_owned();
    let installs = std::cell::Cell::new(0);
    let install = || {
        installs.set(installs.get() + 1);
        stderr_log::Installed::NotAsked
    };
    // 10-08 那一形：HOME 隔离了，家却漏成真家里的那一份。
    let leaked_dir = real.join(".cc-monitor").to_string_lossy().into_owned();
    let leaked = |k: &str| match k {
        crate::platform::child_env::RESIDENT => Some("1".to_string()),
        relay_route_core::DATA_DIR_ENV => Some(leaked_dir.clone()),
        "HOME" => Some(fake_s.clone()),
        _ => None,
    };
    assert_eq!(
        claim_then_log(&own_of(&leaked), &leaked, Some(&real), install)
            .await
            .err(),
        Some(listen::EXIT_BAD_LISTEN_CONFIG)
    );
    // HOME 也没隔离、只带了标记：同样拒。
    let marked = |k: &str| match k {
        crate::platform::child_env::RESIDENT => Some("1".to_string()),
        relay_route_core::SANDBOX_ENV => Some("1".to_string()),
        "HOME" => Some(real_s.clone()),
        _ => None,
    };
    assert_eq!(
        claim_then_log(&own_of(&marked), &marked, Some(&real), install)
            .await
            .err(),
        Some(listen::EXIT_BAD_LISTEN_CONFIG)
    );
    assert_eq!(installs.get(), 0, "拒绝起也接了日志");
    assert!(
        !real.join(".cc-monitor").exists(),
        "拒绝起之前已经往真家里写了东西"
    );
    // 正控：沙箱跑、家在沙箱里 ⇒ 起。
    let boxed = |k: &str| match k {
        crate::platform::child_env::RESIDENT => Some("1".to_string()),
        relay_route_core::SANDBOX_ENV => Some("1".to_string()),
        "HOME" => Some(fake_s.clone()),
        _ => None,
    };
    let (listening, _) = claim_then_log(&own_of(&boxed), &boxed, Some(&real), install)
        .await
        .expect("沙箱里的家却没起来");
    assert!(listening.is_some());
    drop(listening);
    let _ = std::fs::remove_dir_all(&real);
    let _ = std::fs::remove_dir_all(&fake_home);
}
