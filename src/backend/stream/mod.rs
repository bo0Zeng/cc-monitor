//! 进后端的口（最上面那一层）：命令表 · 帧面的分派与取消 · CLI 面的分派 · 对后端其余部分开的门 · 总期限 · 出口声明 · tee 的消费侧（活卡 `live_card` 帧）。
//! 引所有功能；除 `lib.rs` 以外谁都不引它（它住主 crate，拆出去的那些包够不着）。各功能要的协议零件（帧 · typed 命令 · 登记形状 · 复制详情 …）住 [`crate::wire`]。
//! 本机后端问远端后端的那一跳（跨机问答原语）不在这里，住 `dial/remote_ask.rs`（池里那条 SSH 上问一次）。

pub mod catalog; // 列全部命令与用途的那个口（`ccm -- --commands`）：协议参考与 skill 说明书的命令段都照它现打
pub mod claim; // 起进程那一下：选载体 · 抢门牌，抢到了才接 stderr 落盘（`main` 调它一次）
pub mod cli; // 一次性 CLI 面：与帧面共用命令表里同一个 `run`（原 `control/stream::cli.rs`）
pub(crate) mod entry; // 进程入口：起来那一下的装配 · 分流 · 两条载体（库面对外只有它的 `run`，`main.rs` 调一次）
pub(crate) mod flow; // 收流的入口：常驻套接字上的第三档（一条流一条连接，照登记处 `FLOWS` 开）
pub mod inbound; // U6b-1：流连接上的入方向（信封 / 分派 / 取消）＋ 命令表
pub mod oneshot; // 手写的一次性子命令：`(子命令, 实现)` 一张表，`main` 查它分派
pub(crate) mod resync_face; // `resync`（手动对齐）：回包那一栏 `unavailable` 是命令表派生的 ⇒ 住命令表这一层
pub mod tap; // tee 的消费侧（后端这一半）：进程级 tap 口 → 活卡 → 每条流连接最低优先那一路
pub mod topic_body; // 帧里的小成品现算（照主题表的重问那条命令跑它自己的处理器；只由 main 装进 `wire::topic_hook`）
pub mod writer; // 一条流的写者：应答 · 出方向 · tap 三路排空写进那一端（两条载体共用）

// 登记文件点名的实现只住自己那个功能：要读编进来的 `FEATURES` 与功能边判据的认法（`feature_of_file`）。
#[cfg(test)]
#[path = "../../../tests/backend/stream/registry_owner_guard.rs"]
mod registry_owner_guard;
// 多功能包里功能之间只经对方的 `public.rs`：要读编进来的 `FEATURES` 与功能边判据的量法（`named`）。
#[cfg(test)]
#[path = "../../../tests/backend/stream/feature_public_guard.rs"]
mod feature_public_guard;
