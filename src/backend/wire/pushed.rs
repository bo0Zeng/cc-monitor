//! 插件推的 `changed`：一条通用的可丢通道。插件把它那一帧（主题 · `key` · 小成品）交进来，每条流连接的 tap 订这一条照样推出去；
//! tap 不认是哪个插件推的。可丢：落后丢了几帧，客户端下一次变化或重问那条查询就补上（主题表里那几样都登成可丢）。

use crate::wire::Changed;

/// 通道（进程里一条；没人订时推也不出错）。
pub fn changes() -> &'static tokio::sync::broadcast::Sender<Changed> {
    static TX: std::sync::OnceLock<tokio::sync::broadcast::Sender<Changed>> =
        std::sync::OnceLock::new();
    TX.get_or_init(|| tokio::sync::broadcast::channel::<Changed>(256).0)
}

/// 推一帧（此刻没有一条连接订着 ⇒ 没人收，不算错）。
pub fn push(c: Changed) {
    if changes().send(c).is_err() {
        tracing::trace!("pushed changed: no subscriber");
    }
}
