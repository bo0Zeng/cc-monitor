//! 收流的入口：常驻套接字上的第三档（`wire::listen::Admit::Flow`）。一条流一条连接 —— 连上的那一方读完 hello、写一行
//! `cmd_wire::attach::FlowLine`，这里照 `op` 在登记处（`registry::FLOWS`）找那一种流、交它开：开成 ⇒ 回一行 `opened`，
//! 之后这条连接就是那条流的原样字节，交给它搬到任一头走了；开不成 · 不认 ⇒ 回一行 `refused`（那一份失败），关。
//!
//! 买不到：开成之后中途断了的原因只进日志（那条连接上已经是原样字节，没有第二个地方说）。

use crate::common::said::Said;
use crate::wire::detail::failed_said;
use cmd_wire::attach::{FlowLine, FlowReply};
use copy_core::copy_text;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt};

/// 一条要流的连接：`r` · `w` 是它读 · 写的两半（hello 与流那一行都已过了）。搬完（或拒完）才回。
pub(crate) async fn serve<R, W>(flow: FlowLine, mut r: R, mut w: W, own: crate::platform::Own)
where
    R: AsyncBufRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let FlowLine {
        origin, op, args, ..
    } = flow;
    let opening = async {
        match crate::stream::inbound::registry::flow(&op) {
            Some(spec) => (spec.open)(own, origin, args).await,
            None => Err(Said::new(
                cmd_wire::UNKNOWN_COMMAND,
                copy_text("beInbound.dispatch.unhandled", &[("other", &op)]),
            )),
        }
    };
    let mut opening = std::pin::pin!(opening);
    // 开的那一下也看着那一方：它在开成之前就走了（期限到了被丢 · 撤了）⇒ 把正在开的那一下丢掉（远端那条通道 · 持有随之放）。
    // 它照协议等回话、不先写；真先写了字节也不算走，接着等开。
    let opened = tokio::select! {
        o = &mut opening => o,
        peek = r.fill_buf() => {
            let left = !matches!(peek, Ok(b) if !b.is_empty());
            if left {
                tracing::info!("开流的那一方在开成之前走了（{op}）");
                return;
            }
            opening.await
        }
    };
    let run = match opened {
        Ok(run) => run,
        Err(s) => {
            let code = cmd_wire::failed::Failed::code_or_fallback(s.code.clone());
            tracing::info!("一条流没开成（{op}）：{}", s.logged());
            let line = FlowReply::Refused(failed_said(Some(&op), &code, s)).line();
            if let Err(e) = write_reply(&mut w, &line).await {
                tracing::info!("流那一行的回话写不出去（{op}）：{e}");
            }
            return;
        }
    };
    if let Err(e) = write_reply(&mut w, &FlowReply::Opened.line()).await {
        tracing::info!("流那一行的回话写不出去（{op}）：{e}");
        return;
    }
    match run(Box::new(r), Box::new(w)).await {
        Ok(()) => tracing::info!("一条流收了（{op}）"),
        Err(s) => tracing::info!("一条流断了（{op}）：{}", s.logged()),
    }
}

/// 回话那一行（写完即冲：之后那条连接上是原样字节）。
async fn write_reply<W: AsyncWrite + Unpin>(w: &mut W, line: &str) -> std::io::Result<()> {
    w.write_all(line.as_bytes()).await?;
    w.flush().await
}

#[cfg(test)]
#[path = "../../../tests/backend/stream/flow_tests.rs"]
mod tests;
