//! 拨它有确定结局的本机口（测试用）：拨了必被拒的（[`refusing_port`]）· 拨了停在 SYN 上的（[`silent_port`]）。
//!
//! 「绑 `127.0.0.1:0` 拿个口 → 关掉 → 再去拨」不行：关掉之后那个口就回了池子，
//! 机器忙时同一进程或别的进程里的测试正好绑上它 ⇒ 拨通了别人的服务，原因词跟着变（`dial` 那条负载 36 时红过）。
//! 拒的那一个绑上、**不听**：拨它内核当场回拒绝，口一直占着，别人绑不上。占到进程结束。

/// 一个此刻起拨它必被拒的本机口。
pub fn refusing_port() -> u16 {
    let sock = tokio::net::TcpSocket::new_v4().expect("开 socket");
    sock.bind(std::net::SocketAddr::from(([127, 0, 0, 1], 0)))
        .expect("绑口");
    let port = sock.local_addr().expect("口").port();
    // 不 listen：拨它 ⇒ 拒绝；一直占着 ⇒ 别人绑不上同一个口。
    std::mem::forget(sock);
    port
}

/// 一个拨它就停在 SYN 上的本机口（对端不回 SYN，像静默断网的那台）：一个进程一个，头一回用时建。
///
/// 听着、从不 accept，再拿几条连接把它的接受队列填满：队列满了，内核把新来的 SYN 丢掉（Linux 缺省
/// `tcp_abort_on_overflow = 0`），拨它的那一下一直重发 SYN，直到拨的人自己的期限或内核 SYN 超时。
/// 填的那几条与听的那一个都占到进程结束（关了就有空位，口就不静了）。填到哪一条拨不进（短期限内没连上）就是满了。
pub fn silent_port() -> u16 {
    static PORT: std::sync::OnceLock<u16> = std::sync::OnceLock::new();
    *PORT.get_or_init(|| {
        // 接受队列只留一格（`listen(0)`）：填一两条就满。std 的 `bind` 照 128 起听，要填上百条、碰得到 fd 上限。
        // tokio 的 listen 当场登记到当前运行时 ⇒ 另起一条线程现建一个，调用方在不在运行时里都不碍事；登记完转成 std 那一形。
        let l = std::thread::spawn(|| {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_io()
                .build()
                .expect("建运行时");
            let _in = rt.enter();
            let sock = tokio::net::TcpSocket::new_v4().expect("开 socket");
            sock.bind(std::net::SocketAddr::from(([127, 0, 0, 1], 0)))
                .expect("绑口");
            sock.listen(0).expect("听").into_std().expect("转成 std")
        })
        .join()
        .expect("听口那条线程");
        let at = l.local_addr().expect("口");
        let mut fillers = Vec::new();
        let full = (0..16).any(|_| {
            match std::net::TcpStream::connect_timeout(&at, std::time::Duration::from_millis(200)) {
                Ok(s) => {
                    fillers.push(s);
                    false
                }
                Err(_) => true,
            }
        });
        assert!(full, "填了 16 条接受队列还没满：内核在替它收着连接");
        std::mem::forget(fillers);
        std::mem::forget(l);
        at.port()
    })
}

#[test]
fn the_silent_port_never_answers_a_syn() {
    let port = silent_port();
    let at = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let e = std::net::TcpStream::connect_timeout(&at, std::time::Duration::from_millis(300))
        .expect_err("静着的口居然拨通了");
    assert_eq!(e.kind(), std::io::ErrorKind::TimedOut, "{e}");
}

#[test]
fn the_port_refuses_and_stays_taken() {
    let port = refusing_port();
    let e = std::net::TcpStream::connect(("127.0.0.1", port)).expect_err("绑着不听的口居然拨通了");
    assert_eq!(e.kind(), std::io::ErrorKind::ConnectionRefused, "{e}");
    assert!(
        std::net::TcpListener::bind(("127.0.0.1", port)).is_err(),
        "占着的口别人还绑得上 —— 挡不住被捡走"
    );
}
