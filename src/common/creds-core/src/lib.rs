//! **第三方 API key 的唯一住址** —— 装它的类型（本文件）· 它落盘的格式（[`store`]）·
//! 它的权限够不够窄（[`perm`]）。monitor 与远端后端共用同一份。
//!
//! # 这一档保什么、不保什么（〔用 08-26〕选的第三档，逐字抬进来）
//!
//! 三档里选的是「**单独一个文件 · 只给本人 · 不进前端那份配置**」。另两档为什么没选：
//! 系统钥匙串**撞用户逐字「不强依赖本机环境」**（每平台一套 API，目标机还要有对应服务在跑）；
//! 自己加密存文件在单机场景下是**安全剧场**（解密密钥还得放在同一台机器上），
//! 而且它给「已经加密了」的错觉，**会让人放松对回显与日志的警惕，而那两个才是真实泄漏的主要来源**。
//!
//! - **保**：同机器上别的用户读不到 · 顺手打开配置文件不会看见 ·
//!   前端每次读写整份配置时它不在里面。
//! - **不保**：**已经能以你的身份运行程序的人**。这一档挡不住他，**别写成挡得住**。
//!
//! ## ⚠ DPAPI 那条「拷到另一台机器也解不开」的性质，**今天没有**
//!
//! 初稿在 Windows 那半写的是 DPAPI，被〔用 08-26〕同一天的另一条要求推翻：
//! 「**这个 key 能不能直接导入 json, 要求脱离这个前端也能配**」「**即能直接在文件里改**」——
//! 而 DPAPI 存的是一个**二进制密文块，记事本打开是乱码，改不了**。
//! ⇒ 换来手编，付出的就是那条性质。**它从今天起没有了，别在别处再声称它。**
//! （留这段是为了防止下一个人重新捡起 DPAPI —— 治过的病要留住址，不然会复发。）
//!
//! ## ⚠ 远端那一侧：**不许从 SFTP 的 mode 参数拿机密性**〔实@08-27〕
//!
//! 远端原子上传收一个 mode 参数（住 `src/comms/ssh-dial/sftp.rs::put_atomic`），
//! 看起来像是「推上去就是 0600」。
//! 对面是 Windows 时**那不是「不生效」，是「静默地不生效」**，三条读数（分母都在，量于 08-27）：
//! 1. 那个 mode 只以 SFTP v3 的 `SSH_FILEXFER_ATTR_PERMISSIONS` 属性搭在 `SSH_FXP_OPEN` 上
//!    （`russh-sftp` 的 `protocol::file_attrs`）——**顺不顺是服务端的事，协议不回执**；
//! 2. **没有第二次机会**：那一段的头注逐字禁掉了兜底 `set_metadata`
//!    （理由是 OpenSSH sftp-server 上 setstat 会把文件截成 0 字节 —— 而那条理由是在一台
//!    **POSIX** 服务端上量的）；
//!
//! ⇒ 结论：**机密性只能由「真正拿着那份文件的那台机器」自己检查**（这就是 [`perm`] 存在的理由），
//! **不能由写它的那一跳「设一下就当保住了」**。
//! ⚠ 我**没有**对着一台 Windows sftp-server 实打过（那要真机）；上面 1–3 是从本仓代码 +
//! `russh-sftp` 源码读出来的，「服务端可以忽略」这一句是 SFTP v3 的协议性质，**我没量**。
//!
//! # 分工（别把两件事混成一件）
//!
//! - **写**这份文件：每台机器上恰好一个程序写者。每台都是那台的后端 —— 只有账号域那一份 `accounts/relay/file_face.rs`，
//!   只从帧面 `apikey-key-set` 进来（`readonly_guard` 第四层登记）。两侧都开本 crate 的 `harden`。
//! - **读**这份文件：两侧都读。后端里除了上面那一份，一个写都没有 ——
//!   由两条判据兜（`readonly_guard::g6_dependency_signoff` 的写半边引用处判据 ·
//!   `relay::creds_guard` 的 feature 声明判据）。

pub mod perm;
pub mod store;
pub mod token;

use std::fmt;

/// ★★★ **明文字段的唯一可达面**。
///
/// # 为什么是一个**模块**，而不是又一版判据
///
/// 这条性质（不许有第三个明文出口）此前换过**三版人群**，每一版都被一刀绕过：
/// 数 `&self.0` 的字面 ⇒ 被 `as_str()`/`clone()` 绕；按**返回类型**画 ⇒ 被 `pub unsafe fn`
/// 与**出参形**绕；按**函数体提到 `self.0`** 画 ⇒ 被**模块级自由函数**（`fn f(k: &SecretKey) -> &str { &k.0 }`，
/// 写在 `impl` 块之外、同一个模块里，**完全普通的 Rust**）与**块内解构 / 回调形**绕。
///
/// ⚠⚠ 三版共同的错在件计划 `§0i` 里被我写成了一句**不成立的话**：
/// 「『谁碰了 `self.0`』是一个**内在事实**」。**它不是。**
/// `self.0` 只是**够到私有字段的一种写法**，而 **Rust 的私有是模块级的，不是类型级** ——
/// 同模块里任何 item 都合法地够得到它，而那三版判据的窗口都是一个**语法块**。
///
/// ★ 而审计自己写下了那条决定性的话：**「『文本扫描能不能穷举够到私有字段的所有写法』
/// 我给不出分母」**。⇒ **给不出分母的判据，绿了不说明什么。**
/// 再加一版只是把已知能绕的形状少一个，**买不到那条性质**。
///
/// # 今天这一格由**编译器**买
///
/// 字段住在这个**私有模块**里 ⇒ `sealed` 之外的任何代码都够不到它，
/// 无论它写成 `.0` · 解构 · 自由函数 · 回调 · 还没人想出来的第五形。
/// **判据只剩一格小得多、边界清楚得多的活：`sealed` 里登记了哪几个函数。**
/// ⇒ 与本仓一贯的偏好一致（`scanning_guard_registry` 头注逐字）：
/// **让它写不出来，而不是再检测一遍。**
///
/// # 划线依据：**能不能不碰字段就做到**
///
/// - **必须住这里**：`new`（要构造）· `is_configured` / `len` / `is_empty`（要读那个串）·
///   `masked`（要从明文派生）· 两个具名出口。
/// - **刻意留在外面**：`impl fmt::Debug` —— 它写的是一个**常量**，压根不需要碰字段。
///   ★ 把它挪出去买到的是一条**编译器保证**：谁要是想让 `Debug` 印出明文，
///   **它编译不过**（字段私有到 `sealed` 之外），而不是等一条判据去逮它。
///
/// # ⚠⚠ 这一版**没有**买到什么〔`D4` 诚实边界，08-27，逐字〕
///
/// > **`sealed` 里面的代码把明文交给谁，编译器一句话都不管；`expose_for_*` 交出 `&str` 之后，
/// > 全靠原来那几条文本判据。这一版买断了「不许有第三个出口」，没有买「出口之后」。**
///
/// 说得更具体一点，好让下一个人不必再推一遍：
/// - **编译器买断的**是「谁**够得到**那个字段」——这条今天是语言规则，不是文本扫描，
///   分母不归我们给（`D3` 那轮复审逐字写过「文本扫描能不能穷举所有写法**我给不出分母**」，
///   而换形状之后**那个分母是语言给的**）。
/// - **编译器一句话不管的**有两段：
///   ① **`sealed` 内部**：这里面的代码想把明文递给谁都合法 ——
///      挡它的只有 [`SEALED_FNS`] 那张登记表（判据，不是编译器）；
///   ② **出口之后**：`expose_for_auth_header` / `expose_for_persisting` 一旦交出 `&str`，
///      那个 `&str` 去哪儿、被谁 `clone()`、被谁 `{:?}` 印出来，**本模块管不着** ——
///      挡它的是 `creds_store_exits` 的三棵树调用面判据、`relay::creds_guard` 的日志白名单、
///      以及走真子进程的金丝雀 `the_substituted_key_never_shows_up_in_any_of_the_four_exits`（`tests/backend/relay/server_tests.rs`）。
/// ⇒ **别把「编译器保证」读成「明文不可能泄漏」。**它保证的是**一段**，不是全程。
mod sealed {
    /// 一把 key 的明文。
    ///
    /// # 这个类型**存在的唯一理由**是让「顺手打印」这条路不存在
    ///
    /// - **手写 [`fmt::Debug`]**，印出来恒为遮蔽形（见下面那个 impl）；
    /// - **不许** `derive(Debug)`（会把内层 `String` 原样印出来）；
    /// - **不许** `derive(Serialize)`（会把它写进任何一帧 JSON）；
    /// - **不许** `impl Display`（`{}` 是最容易被顺手写出来的那一个）。
    ///
    /// 这三条由 `secret_key_has_no_printing_shortcut` 扫本文件的定义面钉住，命中任一即红。
    ///
    /// # ⚠ 它**认不出**什么（诚实边界 —— 别把这条判据读成「明文不可能泄漏」）
    ///
    /// 1. **别处再定义第二个装 key 的类型**（本判据只扫本文件的定义面；那一形由 guard-core 的
    ///    `creds_store_exits::only_creds_core_defines_a_type_that_wraps_a_secret_string` 扫各棵源码树兜）；
    /// 2. **把明文 `clone()` 进一个普通 `String` 再打印** ——
    ///    一旦出了 [`SecretKey::expose_for_auth_header`] 那道门，本类型就管不着了。
    ///
    /// 这两形由「明文出口有数」那条判据兜（`the_plaintext_has_exactly_five_named_exits`）：出口逐个具名、条数钉死，每一处被逐字钉住。
    /// **两条判据缺一都不成立**：只有本条 ⇒ 换个类型就绕过；只有「明文出口有数」那条 ⇒ 出口有数，
    /// 但那几处拿到的东西照样能被 `{:?}` 印出来。
    ///
    /// 能 `clone()`：复制出来的还是一把 `SecretKey`（照样遮蔽、照样只经具名出口取明文）。
    /// 用它的：续成了而写回在等那一家放写锁时，新令牌留在内存里、每一发各交一份（`accounts/oauth/writeback.rs`）；
    /// 中转口的钥匙在后端宿主那一侧（`relay/key.rs`；门上只拿它做成的比对口）。
    #[derive(Clone)]
    pub struct SecretKey(String);

    impl SecretKey {
        /// 从明文建一把 key。**唯一入口**（内层字段是私有的）。
        pub fn new(raw: impl Into<String>) -> Self {
            SecretKey(raw.into())
        }

        /// 有没有配。**不碰内容** —— 这是判「配没配」的正确问法。
        pub fn is_configured(&self) -> bool {
            !self.0.trim().is_empty()
        }

        /// 明文的字节数。给诊断用；它**不泄漏内容**，但泄漏长度，所以只在本地日志里用。
        pub fn len(&self) -> usize {
            self.0.len()
        }

        /// `len() == 0`。clippy 要求有 `len` 就得有它。
        pub fn is_empty(&self) -> bool {
            self.0.is_empty()
        }

        /// 两份秘密是不是同一串（只回一个布尔；续期写回前比「盘上的还是不是发出去那一份」用）。
        pub fn same_secret(&self, other: &SecretKey) -> bool {
            self.0 == other.0
        }

        /// 递来的一串是不是这一把（只回一个布尔）：定长时间比对（[`super::tokens_match`]），中转口的门比钥匙用。
        pub fn matches(&self, candidate: &str) -> bool {
            super::tokens_match(candidate.as_bytes(), self.0.as_bytes())
        }

        /// **「前端只见掩码」的后端那一半**：给前端看的东西**只有这一个形状**：`••••••••` ＋ 末四位（遮掉的那一段定长，长度不漏）。
        ///
        /// 短到末四位就占了一半的（`<= MASK_KEEP * 2`）**整条遮掉**——
        /// 「留末四位」在一把 8 字符的 key 上等于交出去一半。
        ///
        /// ⚠ 它**不是**「前端只见掩码」的全部：本函数只保证「这条路上出去的是掩码」，
        /// 不保证「没有别的路把明文送出去」。那一格归「明文出口有数」那条。
        pub fn masked(&self) -> String {
            let s = self.0.trim();
            if s.is_empty() {
                return String::new();
            }
            let n = s.chars().count();
            let cover = super::MASK_CHAR.repeat(super::MASK_COVER);
            if n <= super::MASK_KEEP * 2 {
                return cover;
            }
            let tail: String = s.chars().skip(n - super::MASK_KEEP).collect();
            format!("{cover}{tail}")
        }

        /// ★★ **明文出口之一：往上游请求写鉴权头。**
        ///
        /// 跨 crate 的调用处数编译器管不着 ⇒ 由 `creds_store_exits` 那条三棵树判据数（恰好 1 处，后端上游选择拼头值那一行）。
        pub fn expose_for_auth_header(&self) -> &str {
            &self.0
        }

        /// **明文的第二个出口：把它写回那份文件**（`store::merge_key` 一处）。
        /// 落盘必须碰明文，所以单独具名；只对本 crate 可见 ⇒ 本 crate 之外调不到，编译器挡。
        pub(crate) fn expose_for_persisting(&self) -> &str {
            &self.0
        }

        /// ⚠⚠ **明文的第三个出口：续登录令牌那一发的请求体。**
        ///
        /// 订阅号的访问令牌会过期，续它要把**刷新令牌**原样发给令牌端点（放在请求体里，不是鉴权头）——
        /// 它既不是「写鉴权头」也不是「落盘」，硬塞进那两个出口任一个都是把第三个出口藏起来。
        /// ⇒ 第三个具名出口，只在 `token.rs::refresh_body`（拼那一发的请求体）；只对本 crate 可见，同上。
        pub(crate) fn expose_for_token_request(&self) -> &str {
            &self.0
        }

        /// **明文的第四个出口：中转口的钥匙在后端宿主那一侧**（`src/backend/relay/key.rs` 一处）。
        ///
        /// 那把钥匙要派生只许直通那一把（HMAC 的输入）· 落盘 · 插进给 agent 的地址；这几样都在宿主的钥匙模块里，
        /// 经那里一个函数取一次。门上比对不取明文（[`SecretKey::matches`]）。
        pub fn expose_for_relay_key(&self) -> &str {
            &self.0
        }

        /// **明文的第五个出口：起会话时交给那一家进程的长期令牌环境变量**（`src/backend/control/sessions/launch/ccm/mod.rs` 一处）。
        ///
        /// 号目录里用户手放的长期令牌（`claude setup-token` 那一种）要在最终 exec 那一刻设进那个进程的环境（Claude Code 认 `CLAUDE_CODE_OAUTH_TOKEN`）：
        /// 它不是鉴权头、不落盘、不是续期请求体、不是中转钥匙 ⇒ 单独具名。只进那个进程的环境，不进打印出来的命令 · argv · `sh -c` 的参数。
        pub fn expose_for_session_env(&self) -> &str {
            &self.0
        }
    }
}

/// 定长时间的字节比对：**跑完全部**，不提前返回。长度不同直接判不等（长度本来就藏不住）；空串不等于任何串。
///
/// 中转口的门（经 [`SecretKey::matches`]）比钥匙用这一份 —— 定长比对只许有一个住址。
fn tokens_match(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() || a.is_empty() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// 类型本身是公开的；**只有它的字段被关在 `sealed` 里**。
pub use sealed::SecretKey;

/// 掩码留末几位。
pub const MASK_KEEP: usize = 4;

/// 掩码遮掉的那一段：定长几个、用哪个字。
const MASK_COVER: usize = 8;
const MASK_CHAR: &str = "•";

/// **手写的** `Debug` —— 印出来恒为遮蔽形，且**不带长度**（长度也是信息）。
///
/// ⚠ 这个 impl 是「不许顺手打印」的正主：`derive(Debug)` 会把内层 `String` 原样印出来，
/// 而 `{:?}` 出现在 `format!("上游拒绝了：{resp:?}")` 这类错误路径里是**真实泄漏的大头**。
impl fmt::Debug for SecretKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretKey(<已遮蔽>)")
    }
}

/// 从入参解出来那一刻就是 `SecretKey`（先解成串、再经 [`SecretKey::new`]）：写在 `sealed` 之外，够不到字段。
/// 只有解没有写：`Serialize` 照旧没有。
impl<'de> serde::Deserialize<'de> for SecretKey {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d).map(SecretKey::new)
    }
}

#[cfg(test)]
#[path = "../../../../tests/common/creds-core/lib_tests.rs"]
mod tests;

// 测试档的家一开始就是沙箱（`src/common/test-home`）：这一行让链接器把它的启动段带进本 crate 的测试二进制。
#[cfg(test)]
#[used]
static TEST_HOME: fn() = test_home::linked;
