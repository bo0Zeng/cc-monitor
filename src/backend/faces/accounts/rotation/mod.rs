//! accounts 的轮换那一块的帧面：读 · 改 · 切换 · 试跑 · 每号事实，与账号库接上换号要的那几格。

pub mod rotation_act_face; // 帧面：轮换的切换（typed，基础功能层）：拖出来的先后 · 现在用
pub mod rotation_edit_face; // 帧面：轮换配置的写（typed，配置编辑层）：设置 · 存 · 本机用哪份 · 会话进哪个池子 · 策略文件 · 起之前那一笔
pub mod rotation_face; // 换号那一族的帧面宿主：账号库读成上游选择换号要的那几格（两边只在这里接上）
pub mod rotation_facts_face; // 帧面 `rotation-facts`（typed）：每个号此刻的事实，本体在 Hop::facts
pub mod rotation_try_face; // 帧面 `rotation-try`（typed）：拿一份策略原文判一次、推演，不写盘
pub mod rotation_view_face; // 帧面：轮换的读（typed）：策略目录 · 界面四块要的全部
