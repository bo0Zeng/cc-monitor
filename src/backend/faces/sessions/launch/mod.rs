//! sessions 的 launch 子块的帧面：起新的 · 恢复 · 分叉 · 回退 · 存好的几组 · 配置文件。

pub mod fork_face;
pub mod profiles_face; // 配置文件那两条要问控制面的（typed）：profiles-read（有没有 tmux）· profiles-resolve（渲 ccm 那一行）；本体在 control/sessions/launch/aliases/page.rs
pub mod session_batch_face;
pub mod session_open_face; // 帧面 `session-open` · `-facts` · `-dir`：起新的 · 恢复 · 接回一个请求，起新会话框要的这台事实与目录那一问
pub mod session_rewind_face; // 编辑已发的一句、发送那一下的选项（session-rewind-options）：照那一家申报的交出，会话不在这台 ⇒ 交给那台
pub mod sessions_batch_face; // 帧面 `sessions-batch`（typed）：一批会话跨几台，本机同进程做、别的台经常驻问它自己那一组，合好那一句
