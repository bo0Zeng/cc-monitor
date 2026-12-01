//! sessions 的帧面：会话本身在这一层，子块 record · launch · terminals · history 各一个文件夹。

pub mod history;
pub mod launch;
pub mod record;
pub mod terminals;

pub(crate) mod public; // 别的功能要用的 sessions 帧面件只经这一份转出

pub mod compose_hint_face; // 帧面 `compose-hint`（typed）：输入框打 `/` 那张补全列表（判法只住这里，命令表按台 · 会话缓存）
pub mod monitor_board_face; // 监控板那两条（typed）：monitor-board-here（这台那几条的序 · 活不活 · 在跑几个）· monitor-board（问到各台、合成一份）
pub mod outcome_face; // 帧面 `outcome`（typed）：结局不明时按编号问这台结局簿（入参回包与本体住 `wire/outcome/ask.rs`）
pub mod session_arrive_face; // 帧面 `session-arrive`：等起好的会话报到（认法住观测层）
pub mod session_commands_face; // 帧面 `session-commands`（typed）：一条会话能用的斜杠命令与 Skill
pub mod session_mode_face; // 帧面 `session-permission`（typed）：切权限档（按循环键、等重画、读回到了为止；终端没了记下等恢复）
pub mod session_model_face; // 帧面 `session-model`（typed）：换模型（送那一行、从记录读回；终端没了记下等恢复）
pub mod session_self_face; // 帧面 `session-self`（typed）：agent 自问我是哪条会话 · 在哪几组，本体在 history/session_self.rs
pub(crate) mod session_send; // 往一条会话送进一句的本体（在等人不送 · 只剩 shell 不送 · 终端没了恢复再交 · 附件照那一家拼）；只由投递调
pub mod session_set_face; // 帧面 `set-plan` · `set-launch`：补足一组会话要的这台事实与手（配置文件 · 活会话表 · 启动台账的别名 · 起会话 · 组注解）；判定住 control/sessions/session_set.rs
pub mod session_window_face; // 帧面 `session-window`（typed）：↗ 那一问，会话在这台电脑上的哪儿（本机 · 远端同一个形）
pub mod skill; // 单开的两份 skill（ccm-sessions · ccm-drive）的内嵌表：登记处登它们
pub mod specimens; // 格目录里 sessions 那几件成品的样本（成品行登在 `registry/sessions.rs`）
