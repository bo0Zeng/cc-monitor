//! accounts 的帧面：账号与登录在这一层，额度进 `quota/`，轮换进 `rotation/`。

pub mod public; // 给别的功能用的那几样（`ask_account`：这条会话此刻用哪个号问一句）
pub mod quota;
pub mod rotation;

pub mod accounts_face; // 改账号库那几条命令的帧面宿主：本体在 accounts/manage/，接上 apikey 表与别名文件那两步
pub mod launch_account_face; // 起会话挑号要的事实（账号库 · 上次的号）与起之前预标信任：`session-open` · 换号重启 · 会话里切号同一份
pub mod login_face; // 在 app 里登录一个号（`login-*`）· 会话外的需手动清单（进 `sessions-needs`）
pub mod session_account_face; // 帧面 `session-account`（typed）：一条会话的号那一份成品（chip · 徽章 · 手机照画）
pub mod skill; // 单开的两份 skill（ccm-rotation · ccm-quota）的内嵌表：登记处登它们
