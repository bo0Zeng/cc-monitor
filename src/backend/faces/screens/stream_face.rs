//! 看一块屏的那一种「流」（`screen-view`，登在 screens 的 `FLOWS`，收流的入口 `stream::flow` 照名字找它开）：
//! 哪台照 `FlowLine.origin` —— 本机 ⇒ 直连这台屏的 `vnc.sock`；别台 ⇒ 池里那台的连接上（用法 `picture`：族里单拨的小窗口那一条）
//! 开一条通道跑 `ccm -- --screen-attach <id> [--hold]`。两段对拷，每段一次最多搬 `backend_screens::attach::CHUNK`，满了让上游等。
//! 查看器到屏那一向用 `backend-screens` 的切法过接手门（远端那一形在那台过）。带 `hold` ⇒ 这一条攥着持有锁，对拷收了就交回。

use crate::wire::spec::{FlowFuture, FlowRead, FlowRun, FlowWrite};
use backend_screens::attach::{self, CHUNK};
use copy_core::copy_text;
use copy_core::said::Said;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// 这一种流的名字（登记处那一格 · 界面开流时交的 `op`）。
pub const VIEW_OP: &str = "screen-view";

/// `screen-view` 的入参。
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct View {
    screen: String,
    #[serde(default)]
    hold: bool,
}

/// 开一条看屏的流（登记处 `FlowSpec::open`）：入参不对 ⇒ `bad_args`；本机 ⇒ [`open_here`]；别台 ⇒ [`open_there`]。
pub fn open(
    own: crate::platform::Own,
    origin: cmd_wire::Machine,
    args: serde_json::Value,
) -> FlowFuture<Result<FlowRun, Said>> {
    Box::pin(async move {
        let v: View = serde_json::from_value(args).map_err(|e| {
            Said::new(
                "bad_args",
                crate::common::contract::malformed_said(&format!("screen-view args: {e}")),
            )
        })?;
        match origin.host_name() {
            None => open_here(&own, v).await,
            Some(machine) => open_there(machine, v).await,
        }
    })
}

/// 本机的屏：开（屏不在 · 有人持有 · 连接失败各回那一句）· 开成之后对拷（门随搬的那一趟走）。
async fn open_here(own: &crate::platform::Own, v: View) -> Result<FlowRun, Said> {
    let (gate, server) = attach::open(own, &v.screen, v.hold).await?;
    let id = v.screen;
    let own = own.clone();
    Ok(Box::new(
        move |r: FlowRead, w: FlowWrite| -> FlowFuture<Result<(), Said>> {
            Box::pin(async move {
                let record = attach::Record { own: &own, id: &id };
                let ended = attach::pump_recorded(r, w, server, gate, Some(record))
                    .await
                    .map_err(|why| {
                        Said::with_raw(copy_text("beScreens.attach.ended", &[("id", &id)]), why)
                    });
                if v.hold {
                    super::deliver(&own, &id);
                }
                ended
            })
        },
    ))
}

/// 别台的屏：本机问远端那一跳（`dial::remote_ask::open_picture`：照这一端的机器表、用法 `picture`）在那条通道上跑 `--screen-attach`，
/// 等那头说第一句（[`settle_there`]）。
async fn open_there(machine: &str, v: View) -> Result<FlowRun, Said> {
    let argv = face_core::screens::attach_argv(&v.screen, v.hold);
    let carry = crate::dial::remote_ask::open_picture(machine, &argv).await?;
    settle_there(machine, &v.screen, carry).await
}

/// 远端那条通道搬起来之后：开成 ＝ 那头说了第一句（RFB 服务先说话）；第一句之前就关了 ⇒ 没开成，照 `carry` 交回的那台 stderr
/// 末行说（读法只住 `face_core::screens::refusal`，手机核心同一份）。
/// `carry` 拿两头：读查看器上行的那一头 · 写下行的那一头，搬到任一头走了，交回那台 stderr 的末尾。
pub(crate) async fn settle_there<F>(machine: &str, id: &str, carry: F) -> Result<FlowRun, Said>
where
    F: FnOnce(tokio::io::DuplexStream, tokio::io::DuplexStream) -> FlowFuture<Vec<u8>>
        + Send
        + 'static,
{
    let (up_far, up_near) = tokio::io::duplex(CHUNK);
    let (down_far, mut down_near) = tokio::io::duplex(CHUNK);
    // 包上 `Abort`：开的那一下被丢（开流的那一方走了）⇒ 那条通道随之收，不留着。
    let mut task = Abort(tokio::spawn(carry(up_far, down_far)));
    let mut first = vec![0u8; CHUNK];
    let n = down_near.read(&mut first).await.unwrap_or(0);
    if n == 0 {
        let stderr = (&mut task.0).await.unwrap_or_default();
        return Err(face_core::screens::refusal(machine, id, &stderr));
    }
    first.truncate(n);
    Ok(Box::new(
        move |mut r: FlowRead, mut w: FlowWrite| -> FlowFuture<Result<(), Said>> {
            Box::pin(async move {
                let _task = task;
                let mut up_near = up_near;
                if w.write_all(&first).await.is_err() || w.flush().await.is_err() {
                    return Ok(());
                }
                // 任一头走了整条收：查看器关了 ⇒ 上行到头；那头走了 ⇒ 下行到头。丢掉 `_task` 即收那条通道。
                tokio::select! {
                    _ = tokio::io::copy(&mut r, &mut up_near) => {}
                    _ = tokio::io::copy(&mut down_near, &mut w) => {}
                }
                Ok(())
            })
        },
    ))
}

/// 搬着那条通道的任务：被丢 ⇒ 收掉（tokio 的句柄被丢只是脱钩），那条通道随之关。
struct Abort(tokio::task::JoinHandle<Vec<u8>>);

impl Drop for Abort {
    fn drop(&mut self) {
        self.0.abort();
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/screens/stream_face_tests.rs"]
mod tests;
