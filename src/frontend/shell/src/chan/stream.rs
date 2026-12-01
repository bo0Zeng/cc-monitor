//! 通道 · 壳把一条「流」交给本机后端：一条流一条连接。连这个家的常驻后端套接字（`relay_route_core::listen_socket_for`），
//! 读掉 hello，写一行 `cmd_wire::attach::FlowLine`，读回话：`opened` ⇒ 之后这条连接就是那条流的原样字节；`refused` ⇒ 那一份失败。
//! 开成之后造一对进程内的端（[`super::wire::pair`]，每个方向 [`ROOM`] 字节），起一个任务在自己那一端与套接字之间两向对拷，另一端交给路由器。
//!
//! 后端那一侧的入口是 `stream::flow`（常驻套接字上的第三档）。被监护的 stdio 载体（Windows · `CCM_NO_DETACH`）不开套接字 ⇒ 这里连接失败，
//! 与没家 · 没人在听同一形：`layer_no_channel`。期限 · 撤单由路由器的 `settle` 管：这里被丢即收。

use super::wire::{
    err_from_wire, pair, Body, CallError, HopFault, HopId, Op, Origin, OursFault, PeerFault, Piece,
    Reach, StreamEnd, WireErr,
};
use cmd_wire::attach::{FlowLine, FlowReply, Yes};
use comms_inward::line::{read_capped_line, CappedLine};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};

/// 壳这一段每个方向的缓冲（字节）：进程内那一对端的容量，也是一次从套接字读的上限。
pub const ROOM: usize = 64 * 1024;

/// 这一跳在面 A 上的编号：壳 ↔ 本机后端（`wire::HopId` 头注那两跳里的第 1 跳）。
const HOP: u8 = 1;

/// hello 与回话那一行的上限（hello 带能力事实，几十 KiB 级）。
const LINE: cap_core::Cap = cap_core::Cap {
    bytes: 4 << 20,
    over: cap_core::Over::Reject,
};

/// 开一条流（[`super::host::InboundBackends::stream`] 交来的）。
pub async fn open(origin: Origin, op: Op, payload: Body) -> Result<StreamEnd, CallError> {
    let Some(home) = crate::config::resolve_monitor_data_dir() else {
        return Err(comms_inward::backend_route::layer_no_channel(HOP));
    };
    open_at(
        &relay_route_core::listen_socket_for(&home),
        origin,
        op,
        payload,
    )
    .await
}

/// 同上，套接字是入参（判据给一个没人在听的）。
pub(crate) async fn open_at(
    sock: &std::path::Path,
    origin: Origin,
    op: Op,
    payload: Body,
) -> Result<StreamEnd, CallError> {
    let conn = match own_chan::connect(sock).await {
        Ok(c) => c,
        Err(e) => {
            tracing::info!(
                "chan stream: local backend socket {} not reachable: {e}",
                sock.display()
            );
            return Err(comms_inward::backend_route::layer_no_channel(HOP));
        }
    };
    open_on(conn, origin, op, payload).await
}

/// 在一条已经连上的连接上开（判据给一个假后端）。
pub(crate) async fn open_on<S>(
    conn: S,
    origin: Origin,
    op: Op,
    payload: Body,
) -> Result<StreamEnd, CallError>
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    // 这个后端说 JSON：入参在这里才第一次被当成 JSON 读；读不动是调用方用错了。
    let Ok(args) = serde_json::from_slice::<serde_json::Value>(&payload.0) else {
        return Err(OursFault::Misuse.into());
    };
    let (r, mut w) = tokio::io::split(conn);
    let mut r = BufReader::new(r);
    read_line(&mut r, Reach::NotSent).await?;
    let line = FlowLine {
        flow: Yes,
        origin,
        op: op.0,
        args,
    }
    .line();
    if w.write_all(line.as_bytes()).await.is_err() || w.flush().await.is_err() {
        return Err(dropped("write", Reach::Unknown));
    }
    let reply = read_line(&mut r, Reach::Unknown).await?;
    match FlowReply::of(&reply) {
        Some(FlowReply::Opened) => {}
        Some(FlowReply::Refused(f)) => {
            return Err(err_from_wire(
                WireErr::Refused,
                serde_json::to_vec(&f).unwrap_or_default(),
            ))
        }
        // 认不出流那一行的旧后端回的是 attach 那一档的拒绝行：说它不接流，不说坏了。
        None if cmd_wire::attach::AttachReply::of(&reply).is_some() => {
            return Err(CallError::Peer {
                why: PeerFault::Unsupported,
            })
        }
        None => return Err(OursFault::Broken.into()),
    }
    let (mine, theirs) = pair(ROOM);
    tokio::spawn(carry(mine, r, w));
    Ok(theirs)
}

/// 读一行（hello · 回话）。读到头 · 读坏 ⇒ 这一跳断了（`reach` 照此刻流那一行发没发出去）；太长 ⇒ 对面没按协议说话。
async fn read_line<R>(r: &mut BufReader<R>, reach: Reach) -> Result<String, CallError>
where
    R: AsyncRead + Unpin,
{
    let mut buf = Vec::new();
    match read_capped_line(r, &mut buf, LINE).await {
        Ok(CappedLine::Line) => Ok(String::from_utf8_lossy(&buf).into_owned()),
        Ok(CappedLine::TooLong(_)) => Err(OursFault::Broken.into()),
        Ok(CappedLine::Eof) | Err(_) => Err(dropped("read", reach)),
    }
}

/// 第 1 跳断了那一形。
fn dropped(tag: &'static str, reach: Reach) -> CallError {
    CallError::Hop {
        at: HopId { idx: HOP, tag },
        reach,
        why: HopFault::Dropped,
    }
}

/// 自己那一端 ⇄ 套接字，任一头结束整条收：套接字读到头 ⇒ `End(Ok)`；读坏 ⇒ 第 1 跳断了；本端收到结束（或对面不再收）⇒ 断套接字。
async fn carry<R, W>(end: StreamEnd, mut r: BufReader<R>, mut w: W)
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let StreamEnd { tx, mut rx } = end;
    let down = async {
        let mut buf = vec![0u8; ROOM];
        loop {
            match r.read(&mut buf).await {
                Ok(0) => {
                    tx.shut(Ok(()));
                    return;
                }
                Ok(n) => {
                    if tx.send(Body(buf[..n].to_vec())).await.is_err() {
                        return;
                    }
                }
                Err(e) => {
                    tracing::info!("通道：流读本机后端读坏了：{e}");
                    tx.shut(Err(dropped("read", Reach::Unknown)));
                    return;
                }
            }
        }
    };
    let up = async {
        while let Some(p) = rx.recv().await {
            match p {
                Piece::Bytes(b) => {
                    if w.write_all(&b.0).await.is_err() || w.flush().await.is_err() {
                        return;
                    }
                }
                // 对面关了 ⇒ 整条关：本端写的那一半也好好关上（不留成「被丢」那一句）。
                Piece::End(_) => {
                    tx.shut(Ok(()));
                    return;
                }
            }
        }
    };
    tokio::select! {
        () = down => {}
        () = up => {}
    }
    // 收尾：写半边关掉（对面读到头），读那一半随这一趟丢掉。
    if let Err(e) = w.shutdown().await {
        tracing::debug!("通道：流的套接字关写半边：{e}");
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/shell/chan/stream_tests.rs"]
mod tests;
