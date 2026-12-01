//! 报备「Windows 读往返时间（`ssh-dial/tcp_rtt.rs` 补 `SIO_TCP_INFO`）…发版后另排」· 「读得到这条 TCP 真实的握手往返 … ⇒ ≥ `COMPRESS_RTT_FLOOR_US`（5 ms）才压；读不到 ⇒ 压」。
//!
//! Windows 臂在本机只编不跑 ⇒ 它交给内核的那块内存必须与 SDK 逐字节同形：错一个偏移，`RttUs` 读到的是别的字段，
//! 判准会被一个假往返时间带偏（不是「读不到」那种安全的错）。期望值取自 SDK 头文件（`mstcpip.h` · `ws2def.h`），不取自被测定义。

use super::*;

/// `TCP_INFO_v0` 88 字节、`RttUs` 在第 20 字节；`SIO_TCP_INFO` = `_WSAIORW(IOC_VENDOR, 39)`。
#[test]
fn the_windows_tcp_info_request_has_the_sdk_shape() {
    assert_eq!(std::mem::size_of::<TcpInfoV0>(), 88, "TCP_INFO_v0 的大小");
    assert_eq!(std::mem::align_of::<TcpInfoV0>(), 8, "TCP_INFO_v0 的对齐");
    assert_eq!(std::mem::offset_of!(TcpInfoV0, rtt_us), 20, "RttUs 的偏移");
    const IOC_IN: u32 = 0x8000_0000;
    const IOC_OUT: u32 = 0x4000_0000;
    const IOC_VENDOR: u32 = 0x1800_0000;
    assert_eq!(SIO_TCP_INFO, IOC_IN | IOC_OUT | IOC_VENDOR | 39);
}

/// Linux 上拿一个不是 TCP 的句柄问往返时间（内核回 ENOPROTOOPT / ENOTSOCK 一类）⇒ 读不到（`None`），不交一个假数。
#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_handle_that_is_not_tcp_reads_no_round_trip() {
    use std::os::fd::{FromRawFd, IntoRawFd};
    let (a, _b) = std::os::unix::net::UnixStream::pair().expect("开一对 Unix 套接字");
    a.set_nonblocking(true).expect("非阻塞");
    // SAFETY：`a` 的 fd 交出来之后只经这一个 `TcpStream` 持有；问完再交回成 `UnixStream` 关掉，不会关两次。
    let tcp = unsafe { std::net::TcpStream::from_raw_fd(a.into_raw_fd()) };
    let tcp = tokio::net::TcpStream::from_std(tcp).expect("装进运行时");
    assert_eq!(rtt_us(&tcp), None);
    let fd = tcp.into_std().expect("取回").into_raw_fd();
    drop(unsafe { std::os::unix::net::UnixStream::from_raw_fd(fd) });
}
