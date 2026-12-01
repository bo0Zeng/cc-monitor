//! sessions 的控制面：会话本身（报到 · 补足一组）在这一层，子块 launch（起会话一族）· terminals（终端一族）· asks（答批准）· record（输入框上的附件草稿）各一个文件夹。

// 待答登记表（会话里弹的批准 / 提问 / 批计划经答题 hook 挂进来，任一出口答）＋ hook 那一头的客户端（`--answer-hook`）。
pub mod asks;
// 起会话一族：起 · 恢复 · 分叉 · 回退 · 存好的几组 · 起会话用哪个号。
pub mod launch;
// 给别的功能用的那几样（只有转出行；别的功能点 sessions 的控制面只经这一份）。
pub mod public;
// 读记录 · 输入框那一族：输入框上方那一排附件草稿（本机后端替界面走）。
pub mod record;
// 帧命令 `session-arrive`：等起好的会话报到（认法住观测层，抓屏住 terminals）
pub mod session_arrive;
// 帧命令 `set-plan`：补足一组会话的判定（每行已有几个 · 再起几个 · 进哪个组）
pub mod session_set;
// 终端一族：名单 · 抓一屏 · 送字送键 · 实时预览 · 门 · 杀 · tmux 钩子。
pub mod terminals;
