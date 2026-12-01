//! 「**中转层里不要有账号**」的机检：
//! 「中转层不要有账号, 账号就账号中转就中转」。
//!
//! 「中转 ≠ 账号」也落在**物理位置**上：上游选择住 `src/backend/accounts/`，不在中转的目录底下。
//! 本文件把「两层之间到底连着什么」钉成**四条**，不用地板：
//!
//! | # | 它问什么 | 形态 |
//! |---|---|---|
//! | ㈠ | 上游选择的根在哪、有哪几份文件 | 盘上**现推**（唯一一份 `impl Destinations for` 的那个模块）⇔ [`UPSTREAM_SELECTION_FILES`]，两向相等 |
//! | ㈡ | `relay/` 目录里**住着**几份上游选择的文件 | **零命中**（两个人群各自非空，交集为空）|
//! | ㈢ | 中转的生产段**点名**上游选择的地方 | **零命中**（词表从上游选择的声明**现推**，非空；中转的人群非空）|
//! | ㈣ | 上游选择用到中转的哪几样（**接口面有多窄**） | 盘上现解析的路径 ⇔ [`CONTRACT`]，两向相等 |
//!
//! # ㈡ ㈢ 为什么是零命中而不是登记表
//!
//! 搬家之前这两条是两张**残留表**（`relay/` 里住着 4 份上游选择文件 · 中转点名上游选择 3 处），
//! 头注写明「那是一份逐条账，不是放行名单」。搬家那天两张表清空，**表本身也删了**：
//! 留一张空表等于给「往里加一行」留了一个看起来合法的口子。
//! ⇒ 今天谁让中转认识上游选择一样东西、或往 `relay/` 下放回一份上游选择文件，本条当场红，
//!   而改法只有一条：**把那件事交给上游选择**（请求路径走 `Destinations`，启动路径走 `Startup`/`Ready`，
//!   进程装配在 `accounts::relay::host_relay`）。
//!
//! # 买不到什么（照实写）
//!
//! - ㈢ 认的是**名字**（`accounts` ＋ 上游选择在顶层声明的类型/常量名）。经**别的模块转一道手**的
//!   重导出（`pub use` 成另一个名字）它看不见；挡那一形的是 `C2`（通信层成员不许依赖业务模块）
//!   与 Cargo 的依赖图，不是本条。
//! - ㈣ 认的是 `use` 与 `crate::` / `super::` / `self::` 起头的**路径**。一个先 `use` 进来、
//!   再以**别名**用的项，它按 `use` 那一行记（记的是真名），不按别名记 —— 这是对的；
//!   但 `use super::*` 这种**通配**它展不开，会当成一项 `*` 记下来并让相等断言当场红
//!   （宁可红，不假装看懂了）。它按「`use` 这个**词**」找语句：字符串里恰好有一个独立的
//!   `use` 词，会把它到下一个 `;` 之间当成一条 `use` 去解析（多半解析不出路径、被丢掉），
//!   那一段里的行内路径因此漏扫。
//! - 四条都**不买**「上游选择做得对」：那张决策表答得对不对由 `table_tests` 与 `wire_golden` 负责。

#[cfg(test)]
pub(super) mod tests {
    use guard_core::production_code;
    use std::collections::BTreeSet;

    /// 中转在后端里的模块（宿主 `src/backend/relay/`，经它转出中转的契约件）。
    const RELAY_DIR: &str = "relay";
    /// 中转 crate 的文件在后端人群里的住址前缀（`guard_core::module_address` 认作 `comms-outward/<文件>`）。
    const RELAY_CRATE: &str = "comms-outward";

    /// ㈠ 上游选择那棵树里的文件（相对**上游选择的根**）。**相等，不是地板**。
    // 根从 `accounts/` 收窄到 `accounts/relay/`（现推，不是写死）；
    // 账号库管理（`accounts/manage/`）**不是**上游选择，不进本表 —— 它登记在 [`ACCOUNT_DOMAIN_OTHER_FILES`]。
    // +`file_face.rs`：这台机器上那份凭据文件的帧面写口（`apikey-key-set`）与「表里有哪几行」。
    // 它是上游选择自己的状态、同一份文件、同一套格式 ⇒ 住上游选择这棵树；它用到中转的只有 `segment_is_safe`
    // （已在 [`CONTRACT`] 里），接口面一项没变宽。
    // +`endpoint.rs`：起会话那一发走哪、注入什么（`launch-endpoint`）· 账号清单徽章「表里有没有行」（`accounts-list`）——
    // 那张表从 monitor 搬来；它用到中转的只多一样 `our_relay_listening`（见 [`CONTRACT`]）。
    const UPSTREAM_SELECTION_FILES: &[&str] = &[
        "creds.rs",
        "endpoint.rs",
        "file_face.rs",
        "mod.rs",
        "policy.rs",
        // 认号：`/t/` 这一发记给哪个号（起会话的号 · 真带的令牌 · 请求体身份）。
        "recognize.rs",
        // 换号：这个会话这一发走哪个号的料（令牌与身份 · 改写后的请求体）；账号库由宿主读好交进来。
        "rotate.rs",
        // 每条会话一份的上游描述（`ccm` 起会话时留 · 中转开上游那一口按来处读）。
        "session_upstream.rs",
        "table.rs",
        // 第五版那一判：叫策略、缓存到下一个节点（只在节点上判）。
        "turn.rs",
    ];

    /// 账号**域**里、上游选择**之外**的那几份（相对账号域根）。
    ///
    /// 账号域根 = 上游选择根的上一级（现推）。域根自己那份 `mod.rs` 只声明两块、不放代码，
    /// 不算任何一块（由 [`the_two_halves_of_the_account_domain_do_not_reference_each_other`] 钉着）。
    const ACCOUNT_DOMAIN_OTHER_FILES: &[&str] = &[
        // 在 app 里登录一个号（起官方登录子命令、转链接、递码）：账号域，与上游选择零引用。
        "sign_in.rs",
        "manage/aliases.rs",
        "manage/exec.rs",
        "manage/layout.rs",
        // 账号库的只读那一面：账号清单成品 · 会话归属哪个号。
        "manage/library.rs",
        // 各号的 MCP 登录：三态对照（纯）· 在那一家的锁里逐条比对、只换那一条。与上游选择零引用（凭据文件的写口在 `oauth/store`）。
        "manage/mcp_logins.rs",
        "manage/mcp_logins_exec.rs",
        // 各号共用的用户级 MCP：三方对照（纯）· 读改写 · 文件事件触发。账号库管理的一部分，与上游选择零引用。
        "manage/mcp_share.rs",
        "manage/mcp_share_exec.rs",
        "manage/mcp_share_watch.rs",
        "manage/mod.rs",
        "manage/model.rs",
        "manage/scan.rs",
        // 信任在各号之间同步（纯 · 读改写）＋ 起会话前预标：账号库管理的一部分，与上游选择零引用。
        "manage/trust_share.rs",
        "manage/trust_share_exec.rs",
        "manage/verify.rs",
        "manage/wire.rs",
        // 号名与语义位名的字（`_` · `5h` / `7d` 叫什么）：后端拼句与成品 `names` 共用这一处；与上游选择零引用。
        "quota/name_words.rs",
        // 订阅号令牌：读 · 续 · 加锁整份写回。上游选择换到别的订阅号时问它要令牌；它不许认识上游选择与账号库管理。
        "oauth/mod.rs",
        "oauth/store.rs",
        // 续成了、写回在等那一家放写锁：新令牌留在内存里照用，文件事件叫醒写回（有总期限）。
        "oauth/writeback.rs",
        // 续不上那一下记成那个号的事实（需重新登录 · 几点再试），凭据文件一动就不作数：换号那一侧问它，不再每一发去续。
        "oauth/missed.rs",
        // 额度与轮换：额度账（用量的唯一住址）· 每个号的事实（纯拼装）· 节点通道（事实或设置变了的那一刻）。不认识上游选择与账号库管理。
        "quota/facts.rs",
        "quota/ledger.rs",
        "quota/mod.rs",
        "rotation/nodes.rs",
        // quota-probe 的本体：起官方客户端报一次用量、记进额度账（帧面那一半住 faces）。
        "quota/probe.rs",
        // 到点重读：额度账上一窗过了重置时刻，用那个号的用量查询重读一次（唯一一处）。
        "quota/reread.rs",
        // 轮换的基础功能层（纯）：rotation.json 第四版的形 · 一判 · 推演 · 策略代码在沙箱里的调用 · 事实上发不发得出去。不认识上游选择与账号库管理。
        "rotation/rules/book.rs",
        "rotation/rules/code.rs",
        "rotation/rules/decide.rs",
        "rotation/rules/mod.rs",
        "rotation/rules/rollout.rs",
        "rotation/rules/share.rs",
        "rotation/rules/simulate.rs",
        "rotation/rules/standing.rs",
        "rotation/rules/weigh.rs",
        "rotation/schedule/members.rs",
        "rotation/schedule/mod.rs",
        "rotation/schedule/when.rs",
        // 两份账本共用的存取（rotation.json 与配置编辑层那一份）。
        "rotation/mod.rs",
        // 轮换的配置编辑层：策略文件与目录 · 设置的声明 · 新会话用哪份（`rotation.json` 的 `forNew`）。不认识上游选择与账号库管理。
        "rotation/setup/editor.rs",
        "rotation/setup/form.rs",
        "rotation/setup/mod.rs",
        "rotation/setup/script.rs",
        "rotation/setup/shelf.rs",
        "rotation/setup/uses.rs",
        // 额度显示态（纯）：帧面宿主与上游选择出显示态时问它；它不认识上游选择与账号库管理。
        "quota/show.rs",
        // 每发用量的累计（额度账量「1% ≈ 多少」用；tap 口往里记）：它不认识上游选择与账号库管理。
        "quota/spend.rs",
        // 轮换策略的沙箱（Rhai 的上限 · 调用 · 失败的形）：判的时候调它。
        "rotation/strategy/mod.rs",
        // 开窗（用一个号发一句、让 5 小时窗开始计时）：轮换判完交给它、帧命令 `quota-warm` 也落到它；它不认识账号库管理。
        "quota/warm.rs",
    ];

    /// 账号域里**给上游选择用**的那几块（相对账号域根的顶层名）：上游选择可以引它们；
    /// 它们自己不许引上游选择、也不许引账号库管理（否则上游选择经它们绕到了账号库管理）。
    const SERVICE_BLOCKS: &[&str] = &["oauth", "quota", "rotation"];

    /// ㈣ 上游选择用到的中转的东西（相对 `backend_relay::` 的路径）—— **接口面就这么宽**。
    ///
    /// | 项 | 为什么上游选择要它 |
    /// |---|---|
    /// | `Destinations` · `Destination` · `AuthSwap` · `Mode` · `RouteKey` | 请求路径上那一问一答|
    /// | `Startup` · `Ready` | 启动路径上那两步（起监听前验配置 · 起监听后交出 `Destinations`）|
    /// | `host` | 常驻后端进程内起中转的装配（`accounts::relay::host_relay` 把 `Rotating` 递进中转的入口）。依赖方向只许上游选择 → 中转，所以装配住这一侧 |
    /// | `Base` | 一行的上游是什么 —— 中转的**传输原语**，上游选择解析它、焊进行里、原样交回 |
    /// | `segment_is_safe` | 「这个账号 id 当得了路由段吗」与中转切键用的是**同一个谓词**（`route.rs` 头注逐字论证过为什么不许各写一份）|
    ///
    /// ⚠ 后两项经 `relay/mod.rs` 的 `pub(crate) use` 交出去（`upstream` / `route` 两个模块本身仍私有）
    ///   ⇒ 契约面上的每一样都住那一个文件。
    /// ⚠ 多一项 = 上游选择又伸手拿了中转一样东西（要来这里说清为什么）；少一项 = 表腐了。
    const CONTRACT: &[&str] = &[
        // 中转交给上游选择看的那一发请求（流标签 ＋ 请求体）：去处按会话换号要它。
        "Ask",
        // 那一发里名单上的下游鉴权头（`Ask::credentials` 的类型）：上游选择照令牌认这一发用的是谁的号，只在进程里比。
        "Credentials",
        "AuthSwap",
        "Base",
        "Destination",
        "Destinations",
        // 来处 ⇒ 那条会话的出网描述那只手的形状：`host_relay` 把读 `session_upstream` 的那一只递进 `host`。
        "EgressOf",
        "Mode",
        "Ready",
        "RouteKey",
        // 回包头读完那一刻中转交回来的东西（`observe`：额度账按号记账）。
        "Heard",
        "Startup",
        // 常驻后端进程内起中转的入口；上游选择的 `host_relay` 把 `Rotating` 递进去。
        "host",
        // tee 的落点：`host_relay` 只把宿主交进来的那个 tap 口原样递给 `host`（不碰它交出去的任何一件事）。
        "TapPort",
        // 把这台的钥匙插进地址（`ccm` exec 那一刻 · 「待办」里直接敲的也走中转那一段；只交插好的地址，插哪一把按地址的路由）。
        "keyed_with_key_on_disk",
        // 非得经 shell 那一趟、`/t/` 地址照字面插的只许直通那一把（根钥匙派生，`ccm` 拼那一行时要）。
        "pass_key_on_disk",
        // 非得经 shell 那一趟、`/s/` 地址照字面插的那一条路由的路由钥匙（根钥匙派生，`ccm` 拼那一行时要）。
        "route_key_on_disk",
        // 一条地址该插哪一把（按路由前缀：`/s/` 那一条路由的路由钥匙 · `/t/` 只许直通）：`ccm` 拼那一行时问这条地址插不插直通那一把。
        "KeyKind::for_url",
        "KeyKind::Pass",
        // 出成品时问「这台机器上我们的中转在不在听」（账号清单徽章 · 别名预览那一面）。
        "our_relay_listening",
        // `run`（`--relay` 进程的中转入口）随那一形删了。
        "segment_is_safe",
        // 装表时读一条 `base_url`：形状判定住共享 crate `upstream_url_core`，装成 `Base` 与形状那几句住中转宿主（同一份，oauth 令牌端点也读它）。
        "base_of",
        "base_from",
        "shape_said",
    ];

    // ── 语料 ────────────────────────────────────────────────────────────────

    /// 整个后端 crate 的生产段：`(相对 src/backend 的路径, 生产段文本)`。
    fn crate_production() -> Vec<(String, String)> {
        let root = guard_core::addr::backend_src_root();
        let files: Vec<(String, String)> = guard_core::scan_tree!(&root, &["rs"])
            .into_iter()
            .map(|(p, raw)| {
                // 中转 crate 住 `src/comms/outward/`（后端人群声明里的兄弟树）⇒ 按模块住址认（`comms-outward/…`）。
                let rel = guard_core::module_address(&root, &p);
                (rel, production_code(&raw))
            })
            .collect();
        assert!(files.len() >= 30, "只扫到 {} 份 —— 取法坏了", files.len());
        files
    }

    /// ㈠ 上游选择的根（相对 `src/backend/` 的目录，带尾 `/`）—— **从盘上现推**：
    /// 整个 crate 生产段里**唯一**一处 `impl Destinations for` 所在的那个模块。
    ///
    /// ★ 为什么不写死成一个常量：写死的话，「上游选择在哪」与「上游选择有哪几份」两侧同源，
    ///   搬了家而忘了改常量，本文件会继续去扫一个空目录 —— 恒绿。
    fn upstream_selection_root(files: &[(String, String)]) -> String {
        // ⚠ 用有边界的计数（`count_word`），不用裸子串：`impl Destinations for` 的两端都是标识符字符，
        //   裸子串会把 `impl DestinationsForX` 这种认成一处（`needle_anchor_registry` 那条递减棘轮治的正是这一族）。
        let hits: Vec<(&String, usize)> = files
            .iter()
            .map(|(rel, prod)| (rel, count_word(prod, "impl Destinations for")))
            .filter(|(_, n)| *n > 0)
            .collect();
        assert!(
            hits.len() == 1 && hits[0].1 == 1,
            "`impl Destinations for` 应当在生产段里**恰好一处**（上游选择唯一的决策点），实得 {hits:?}"
        );
        let f = hits[0].0;
        let dir = match f.strip_suffix("mod.rs") {
            Some(d) => d.to_string(),
            None => panic!(
                "上游选择的实现住在 `{f}` —— 它不是一个 `mod.rs`，本文件认不出它的「树」。\n\
                 上游选择是一棵树（表 · 凭据 · 热重载），不是一份文件；真改成单文件了就回来改这里。"
            ),
        };
        dir
    }

    /// 上游选择的模块路径（`crate::` 之后的段），由它的根目录现算。
    /// 上游选择的根（盘上现推）交给兄弟判据用 —— `creds_guard` 拿它核
    /// 「中转日志白名单圈的账号那棵，恰好是上游选择这棵子树」，不自己再写第二把推法。
    pub(in crate::accounts) fn upstream_selection_root_from_disk() -> String {
        upstream_selection_root(&crate_production())
    }

    /// 上游选择自己的模块名（根目录的模块路径的最后一段）：现推不写死。
    fn module_name_of_root(root: &str) -> String {
        module_of_dir(root)
            .pop()
            .unwrap_or_else(|| panic!("上游选择根 `{root}` 推不出模块名"))
    }

    /// 一个目录（带尾 `/`）挂成的模块路径：就是它那份 `mod.rs` 的。
    fn module_of_dir(dir: &str) -> Vec<String> {
        module_of_path(&format!("{}/mod.rs", dir.trim_end_matches('/')))
    }

    /// 照住址直读的模块路径：`a/b/mod.rs` ⇒ `[a,b]`；`a/b.rs` ⇒ `[a,b]`。
    fn module_of_path(rel: &str) -> Vec<String> {
        let stem = rel.strip_suffix(".rs").unwrap_or(rel);
        let mut segs: Vec<String> = stem.split('/').map(str::to_string).collect();
        if segs.last().map(String::as_str) == Some("mod") {
            segs.pop();
        }
        segs
    }

    fn is_ident(c: char) -> bool {
        c.is_ascii_alphanumeric() || c == '_'
    }

    /// `word` 在 `text` 里**第一次作为完整标识符**出现的位置（两侧都不是标识符字符）。
    ///
    /// ⚠ 本文件所有「在盘上文本里找一个词」都走它（或 [`count_word`]），不走裸子串：
    ///   匹配单位比事实小，事实被撑大了判据照样绿（`needle_anchor_registry` 那条递减棘轮治的那一族）。
    fn find_word(text: &str, word: &str) -> Option<usize> {
        let mut from = 0usize;
        while let Some(rel) = text[from..].find(word) {
            let at = from + rel;
            let end = at + word.len();
            let before = text[..at].chars().next_back();
            let after = text[end..].chars().next();
            if !before.is_some_and(is_ident) && !after.is_some_and(is_ident) {
                return Some(at);
            }
            from = end;
        }
        None
    }

    /// `word` 在 `text` 里作为**完整标识符**出现几次。
    /// 后端顶层模块名（`lib.rs` 生产段里的 `mod <名>;` · 拆成包的那几层挂回来的 `use backend_<包> as <名>;`，`#[path]` 挂进来的判据不算）。
    fn top_level_modules() -> BTreeSet<String> {
        let lib = std::fs::read_to_string(guard_core::addr::backend_src_root().join("lib.rs"))
            .expect("读 lib.rs");
        let prod = guard_core::production_code(&lib);
        let lines: Vec<&str> = prod.lines().map(str::trim).collect();
        lines
            .iter()
            .enumerate()
            .filter(|(i, _)| *i == 0 || !lines[i - 1].starts_with("#[path"))
            .filter_map(|(_, l)| {
                l.strip_prefix("mod ").or_else(|| {
                    l.strip_prefix("use backend_")
                        .and_then(|r| r.split_once(" as "))
                        .map(|(_, name)| name)
                })
            })
            .filter_map(|r| r.split(';').next())
            .map(|n| n.trim().to_string())
            .collect()
    }

    fn count_word(text: &str, word: &str) -> usize {
        let mut n = 0usize;
        let mut rest = text;
        while let Some(at) = find_word(rest, word) {
            n += 1;
            rest = &rest[at + word.len()..];
        }
        n
    }

    /// ㈢ 的词表：`accounts` ＋ 上游选择在**顶层**声明的类型 / trait / 常量 / 静态量的名字（现推）。
    ///
    /// ⚠ 只收**类型级**的名字，不收函数名：函数名里有 `build` / `load` / `new` 这类通用词，
    ///   中转自己就有 `.load(SeqCst)` —— 收进来就是假阳，而假阳会训练人绕开判据。
    fn upstream_selection_vocabulary(selection: &[&(String, String)]) -> BTreeSet<String> {
        let mut out: BTreeSet<String> = BTreeSet::new();
        out.insert("accounts".to_string());
        // 这里原先还硬插上游选择自己的模块名（`apikey`）。模块改名 `upstream` 之后它与中转自己的
        //   `relay::upstream`（传输原语 `Base`）同名 ⇒ 在 ㈢ 里当场假红，**不再插**。射程不变窄：中转要点名
        //   上游选择，路径必经 `accounts`（上一行）；「`use` 进来再以裸模块名用」那一写法的 `use` 行本身也带 `accounts`。
        //   账号域内部那条（账号库管理 ↔ 上游选择）仍要这个名字 ⇒ 由那条判据自己从根目录现推、单独加（[`module_name_of_root`]）。
        for (_, prod) in selection {
            out.extend(prod.lines().filter_map(declared_type_name));
        }
        out
    }

    /// 一行声明的类型级名字（类型 · trait · 常量 · 静态量）；不是这样一行 ⇒ `None`。
    fn declared_type_name(line: &str) -> Option<String> {
        let t = guard_core::strip_visibility(line.trim_start());
        ["struct ", "enum ", "trait ", "const ", "static ", "type "]
            .iter()
            .find_map(|kw| t.strip_prefix(kw))
            .map(|rest| {
                rest.chars()
                    .take_while(|c| is_ident(*c))
                    .collect::<String>()
            })
            // `const fn x` 那一形会推出 `fn` —— 关键字不是声明的名字。
            .filter(|name| !name.is_empty() && !["fn", "mut", "unsafe"].contains(&name.as_str()))
    }

    /// 一份文件生产段里的 `use …;`（可跨行）展开成一条条（路径 · 它在这份文件里绑的名字），另交剥掉这几句之后的代码。
    /// `use 甲::X as Y` 绑的是 `Y`（`as` 前后是什么空白都认）；`*` 绑的名字是 `*`。
    fn use_items(prod: &str) -> (Vec<(String, String)>, String) {
        let mut items = Vec::new();
        let mut rest = String::new();
        let mut s = prod;
        while let Some(at) = find_word(s, "use") {
            rest.push_str(&s[..at]);
            // 一句 `use` 只在语句开头：前面（去掉空白）是文件头 · `;` · 花括号 · 属性的 `]` · `pub` / `pub(…)`。
            // 串里的 `use`（前面是 `"` 之类）不是一句 `use`，照代码留着。
            let before = rest.trim_end();
            let starts = before.is_empty()
                || before.ends_with([';', '{', '}', ']'])
                || before.ends_with("pub")
                || (before.ends_with(')')
                    && before
                        .rfind("pub(")
                        .is_some_and(|k| !before[k..].contains(['\n', ';'])));
            if !starts {
                rest.push_str("use");
                s = &s[at + 3..];
                continue;
            }
            let Some(end) = s[at..].find(';') else { break };
            // 别名在删空白之前记成 `路径@别名`（`@` 不是标识符字符，也不在 `use` 树里出现）。
            let body = s[at + 3..at + end]
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .replace(" as ", "@");
            for p in expand_use(&body) {
                let item = match p.split_once('@') {
                    Some((path, alias)) => (path.to_string(), alias.to_string()),
                    None => {
                        let name = p.rsplit("::").next().unwrap_or_default().to_string();
                        (p, name)
                    }
                };
                items.push(item);
            }
            s = &s[at + end + 1..];
        }
        rest.push_str(s);
        (items, rest)
    }

    /// ㈣ 把一段 `use` 树展开成完整路径：`a::{b, c::{d, e}}` ⇒ `a::b` · `a::c::d` · `a::c::e`。
    fn expand_use(tree: &str) -> Vec<String> {
        let tree: String = tree.chars().filter(|c| !c.is_whitespace()).collect();
        fn go(prefix: &str, t: &str, out: &mut Vec<String>) {
            match t.find('{') {
                // ⚠ 别名（`as x`）由调用方在删空白**之前**改写成 `路径@别名`（[`use_items`]）：删完空白就认不出了。
                None => out.push(format!("{prefix}{t}")),
                Some(open) => {
                    let head = &t[..open];
                    let inner = &t[open + 1..t.len() - 1];
                    // 顶层逗号分割（跳过嵌套花括号里的逗号）。
                    let mut depth = 0i32;
                    let mut cur = String::new();
                    let mut parts: Vec<String> = Vec::new();
                    for c in inner.chars() {
                        match c {
                            '{' => depth += 1,
                            '}' => depth -= 1,
                            ',' if depth == 0 => {
                                parts.push(std::mem::take(&mut cur));
                                continue;
                            }
                            _ => {}
                        }
                        cur.push(c);
                    }
                    parts.push(cur);
                    for p in parts.into_iter().filter(|p| !p.is_empty()) {
                        go(&format!("{prefix}{head}"), &p, out);
                    }
                }
            }
        }
        let mut out = Vec::new();
        go("", &tree, &mut out);
        out
    }

    /// 把一条相对路径按「写在 `file_mod` 这个模块里」解析成绝对段（`crate::` 之后）。
    /// `crate` 是这份文件所在的那个包（住址第一段：`accounts/…` ⇒ `accounts`，`relay/…` ⇒ `relay`）；
    /// `backend_relay` 是中转宿主那个包（`relay`）。
    /// 起头是这份文件所在那个包的名字（包根 `extern crate self as …`）⇒ 同 `crate`。
    /// 认不出起头（不是 `crate` / `super` / `self` / `backend_relay` / 本包名）⇒ `None`（别的 crate 或本地名）。
    fn resolve(file_mod: &[String], path: &str) -> Option<Vec<String>> {
        // 前导 `::`（`::外部包::…`）：第一段就是包名。
        let segs: Vec<&str> = path
            .strip_prefix("::")
            .unwrap_or(path)
            .split("::")
            .collect();
        let own = file_mod.first().map(String::as_str);
        let mut i = 0usize;
        let mut cur: Vec<String> = match segs.first().copied() {
            Some("crate") => {
                i = 1;
                // 包根 `extern crate self as <包名>;`：本包里惯写的 `crate::<包名>::…` 就是 `crate::…`。
                if segs.len() > 2 && segs.get(1).copied() == own {
                    i = 2;
                }
                own.into_iter().map(str::to_string).collect()
            }
            Some("backend_relay") => {
                i = 1;
                vec![RELAY_DIR.to_string()]
            }
            Some("self") => {
                i = 1;
                file_mod.to_vec()
            }
            Some("super") => file_mod.to_vec(),
            // 本包的名字（包根 `extern crate self as <包名>;`）同 `crate`。
            Some(name) if segs.len() > 1 && own == Some(name) => {
                i = 1;
                vec![name.to_string()]
            }
            _ => return None,
        };
        while segs.get(i) == Some(&"super") {
            cur.pop()?;
            i += 1;
        }
        // 退过了包根（第一段是包）：不是一条成立的路径。
        if cur.is_empty() {
            return None;
        }
        cur.extend(segs[i..].iter().map(|s| (*s).to_string()));
        Some(cur)
    }

    /// ㈣ 一份文件生产段里所有**指向模块树**的路径（`use` 展开 ＋ 行内 `crate::` · `super::` · `self::` ·
    /// `backend_relay::` · `<本包名>::` 起头的），
    /// 解析成绝对段。
    fn paths_in(rel: &str, prod: &str) -> Vec<Vec<String>> {
        let file_mod = module_of_path(rel);
        // ① `use …;`（可跨行）：别名按真名记。
        let (items, rest_code) = use_items(prod);
        let mut out: Vec<Vec<String>> = items
            .iter()
            .filter_map(|(path, _)| resolve(&file_mod, path))
            .collect();
        // ② 行内路径：`crate::a::b` / `super::x` / `self::y` / `backend_relay::z` / `<本包名>::w`。
        let b = rest_code.as_str();
        let own_root = file_mod
            .first()
            .map(|p| format!("{p}::"))
            .unwrap_or_default();
        let roots = [
            "crate::",
            "super::",
            "self::",
            "backend_relay::",
            own_root.as_str(),
        ];
        for root in roots.into_iter().filter(|r| !r.is_empty()) {
            let mut from = 0usize;
            while let Some(r) = b[from..].find(root) {
                let at = from + r;
                from = at + root.len();
                if b[..at].chars().next_back().is_some_and(is_ident)
                    // 本包名接在别的路径段后面（`crate::accounts::` · `cmd_wire::accounts::`）不是起头；
                    // 前导 `::`（`::accounts::…`）是起头。
                    || (root == own_root
                        && b[..at]
                            .strip_suffix("::")
                            .is_some_and(|p| p.chars().next_back().is_some_and(is_ident)))
                {
                    continue;
                }
                let tail: String = b[at..]
                    .chars()
                    .take_while(|c| is_ident(*c) || *c == ':')
                    .collect();
                let tail = tail.trim_end_matches(':');
                if let Some(abs) = resolve(&file_mod, tail) {
                    out.push(abs);
                }
            }
        }
        out
    }

    /// ㈣ 上游选择这批文件用到的中转的项（相对 `backend_relay::`）。
    fn contract_used(selection: &[&(String, String)], sel_mod: &[String]) -> BTreeSet<String> {
        let relay = vec![RELAY_DIR.to_string()];
        let mut out = BTreeSet::new();
        for (rel, prod) in selection {
            for abs in paths_in(rel, prod) {
                if abs.starts_with(&relay) && !abs.starts_with(sel_mod) && abs.len() > 1 {
                    out.insert(abs[1..].join("::"));
                }
            }
        }
        out
    }

    // ── 判据本体 ────────────────────────────────────────────────────────────

    /// ★★★ 「**中转层里不要有账号**」—— 四条两向集合相等（逐条见模块头注那张表）。
    #[test]
    fn the_relay_layer_holds_no_accounts() {
        let files = crate_production();
        let root = upstream_selection_root(&files);
        let sel_mod = module_of_dir(&root);
        let selection: Vec<&(String, String)> = files
            .iter()
            .filter(|(rel, _)| rel.starts_with(&root))
            .collect();

        // ㈠ 上游选择那棵树有哪几份：盘上现推 ⇔ 登记。
        let on_disk: BTreeSet<String> = selection
            .iter()
            .map(|(rel, _)| rel[root.len()..].to_string())
            .collect();
        let registered: BTreeSet<String> = UPSTREAM_SELECTION_FILES
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        assert_eq!(
            on_disk, registered,
            "上游选择（根 `{root}`，由唯一那处 `impl Destinations for` 现推）的文件对不上登记。\n\
             加/减了文件就回来改 `UPSTREAM_SELECTION_FILES`，并重读下面三条 —— 它们的人群都从这里来。"
        );

        // ㈡ 中转里住着几份上游选择：**零命中**。反空真：两个人群各自非空（交集为空不是因为扫不到）。
        let relay_files: Vec<&(String, String)> = files
            .iter()
            .filter(|(rel, _)| rel.starts_with(&format!("{RELAY_CRATE}/")))
            .collect();
        assert!(
            relay_files.len() >= 7 && !selection.is_empty(),
            "人群取空了：中转 crate 扫到 {} 份、上游选择扫到 {} 份 —— 下面的「交集为空」此刻在空转",
            relay_files.len(),
            selection.len()
        );
        let resident: Vec<&String> = selection
            .iter()
            .map(|(rel, _)| rel)
            .filter(|rel| rel.starts_with(&format!("{RELAY_DIR}/")))
            .collect();
        assert!(
            resident.is_empty() && !root.starts_with(&format!("{RELAY_DIR}/")),
            "🔴 上游选择又住回了中转层底下（根 `{root}`）：{resident:?}\n\
             用户逐字：「中转层不要有账号, 账号就账号中转就中转」。把它挪回 `src/backend/accounts/`。"
        );

        // ㈢ 中转点名上游选择：**零命中**。反空真：词表非空、且同一把尺子在上游选择自己的文件里数得到那些词。
        let vocab = upstream_selection_vocabulary(&selection);
        assert!(
            vocab.len() >= 5 && vocab.contains("Accounts") && vocab.contains("RoutingTable"),
            "上游选择的词表只推出 {vocab:?} —— 推法坏了，下面那条在空转"
        );
        // 词表里除 `accounts`（模块自己的名字，它自己的代码里不必出现）之外，每个词都得在上游选择
        // 自己的生产段里被**同一把尺子**数到 —— 数不到就是尺子瞎了，下面的零命中是空真。
        let unseen: Vec<&String> = vocab
            .iter()
            .filter(|w| *w != "accounts")
            .filter(|w| !selection.iter().any(|(_, prod)| count_word(prod, w) > 0))
            .collect();
        assert!(
            unseen.is_empty(),
            "同一把尺子在上游选择自己的文件里数不到这些词：{unseen:?} —— 尺子是瞎的"
        );
        let mut named: Vec<String> = Vec::new();
        for (rel, prod) in &relay_files {
            for w in &vocab {
                let n = count_word(prod, w);
                if n > 0 {
                    named.push(format!("{rel}: `{w}` ×{n}"));
                }
            }
        }
        assert!(
            named.is_empty(),
            "🔴 中转层（`relay/` 的生产段）点名了上游选择：\n  {}\n\
             **别加例外** —— 把那件事交给上游选择：请求路径走 `Destinations`，启动路径走 `Startup`/`Ready`，\
             进程装配在 `accounts::relay::host_relay`。",
            named.join("\n  ")
        );

        // ㈣ 上游选择用到中转的哪几样：盘上现解析 ⇔ 登记。
        let used = contract_used(&selection, &sel_mod);
        let contract: BTreeSet<String> = CONTRACT.iter().map(|s| (*s).to_string()).collect();
        assert_eq!(
            used, contract,
            "上游选择用到的中转的东西与登记的契约面对不上。\n\
             多出来的 = 上游选择又伸手拿了中转一样东西（来 `CONTRACT` 说清为什么，或者别拿）；\n\
             少了的 = 表腐了。"
        );
    }

    /// 反空真：三把尺子（数词 · 展 `use` · 解析相对路径）在**合成**文本上都认得出它们该认的，
    /// 也**不**把它们不该认的认进来。没有这一条，尺子坏成恒空之后上面那条照样可能绿
    /// （㈢ ㈣ 两侧都空的那一形）。
    #[test]
    fn the_rulers_of_the_upstream_selection_guard_are_not_blind() {
        // 数词：认完整标识符，不认子串。
        assert_eq!(
            count_word("use super::accounts; let x = accounts::Boot;", "accounts"),
            2
        );
        assert_eq!(count_word("let my_accounts = 1; accountsX", "accounts"), 0);
        // 展 `use`：嵌套花括号与别名。
        let mut got = expand_use("super::{a, b::{c, d}}");
        got.sort();
        assert_eq!(got, vec!["super::a", "super::b::c", "super::b::d"]);
        // 解析：同一句 `super::super::X` 在不同深度的文件里指向不同的模块。
        let deep = paths_in(
            "relay/accounts/x.rs",
            "use super::super::server::Relay;\nfn f() { super::table::build(); }\n",
        );
        assert!(deep.contains(&vec!["relay".into(), "server".into(), "Relay".into()]));
        assert!(deep.contains(&vec![
            "relay".into(),
            "accounts".into(),
            "table".into(),
            "build".into()
        ]));
        // 别名按真名记。
        let aliased = paths_in("relay/accounts/mod.rs", "use super::Mode as M;\n");
        assert_eq!(aliased, vec![vec!["relay".to_string(), "Mode".to_string()]]);
        // 搬家之后的写法（`backend_relay::…`）解析到同一处 —— ㈣ 那张表搬家不用改。
        let moved = paths_in(
            "accounts/mod.rs",
            "use backend_relay::{Mode, upstream::Base};\n",
        );
        assert!(moved.contains(&vec!["relay".to_string(), "Mode".to_string()]));
        assert!(moved.contains(&vec![
            "relay".to_string(),
            "upstream".to_string(),
            "Base".to_string()
        ]));
        // 外部 crate 的路径不算（不是 `crate`/`super`/`self` 起头）。
        assert!(paths_in(
            "relay/accounts/mod.rs",
            "use creds_core::store::AuthStyle;\n"
        )
        .is_empty());
    }

    // ── 账号域的两块互不引用 ─────────────────────────────────

    /// ★ 同名的类型按它从哪条路径来认：一份文件 `use` 进来的同名类型（别处的模块 · 别的包）不算对面的名字；
    /// 没有那一行 `use`、裸写那个名字照样算；从对面那棵树 `use` 进来的照样算（路径那一检也认得）。
    #[test]
    fn a_same_named_type_is_told_apart_by_the_path_it_comes_from() {
        let sel = vec![vec!["accounts".to_string(), "relay".to_string()]];
        let vocab: BTreeSet<String> = ["Loaded".to_string()].into();
        let file = |body: &str| ("accounts/rotation/mod.rs".to_string(), body.to_string());
        let elsewhere = file(
            "use crate::common::own_state::{Doc, Ledger, Loaded};\nstruct S { l: Loaded<u8> }\n",
        );
        assert_eq!(
            cross_refs(&[&elsewhere], &sel, &vocab),
            Vec::<String>::new()
        );
        let other_crate =
            file("use backend_common::own_state::Loaded;\nstruct S { l: Loaded<u8> }\n");
        assert_eq!(
            cross_refs(&[&other_crate], &sel, &vocab),
            Vec::<String>::new()
        );
        let bare = file("struct S { l: Loaded }\n");
        assert_eq!(
            cross_refs(&[&bare], &sel, &vocab),
            vec!["accounts/rotation/mod.rs: `Loaded` ×1".to_string()]
        );
        let theirs = file("use crate::relay::creds::Loaded;\nstruct S { l: Loaded }\n");
        let hits = cross_refs(&[&theirs], &sel, &vocab);
        assert!(
            hits.contains(
                &"accounts/rotation/mod.rs: 路径 `accounts::relay::creds::Loaded`".to_string()
            ) && hits.contains(&"accounts/rotation/mod.rs: `Loaded` ×1".to_string()),
            "{hits:?}"
        );
        // 别名：`use 别处::Loaded as L` 绑的是 `L`、不是 `Loaded` ⇒ 裸写的 `Loaded` 照样算。
        let aliased =
            file("use crate::common::own_state::Loaded as L;\nstruct S { l: L, m: Loaded }\n");
        assert_eq!(cross_refs(&[&aliased], &sel, &vocab).len(), 1);
        // 这份文件自己的枚举里有个同名变体：声明它的那一行 · `自家枚举::名` 都是自己的，不算。
        let vocab: BTreeSet<String> = ["Seen".to_string()].into();
        let own_variant = file(
            "pub enum Change {\n    /// 看见\n    Seen(BTreeMap<String, u64>),\n    Pools { a: u8 },\n}\n\
             fn f(c: Change) { if let Change::Seen(m) = c {} }\n",
        );
        assert_eq!(
            cross_refs(&[&own_variant], &sel, &vocab),
            Vec::<String>::new()
        );
        // 别的文件用那个变体（`Change::Seen`，`Change` 从别处 `use` 进来）：也不算。
        let qualified = file(
            "use self::rules::book::{Book, Change};\nfn f(c: Change) { matches!(c, Change::Seen(_)); }\n",
        );
        assert_eq!(
            cross_refs(&[&qualified], &sel, &vocab),
            Vec::<String>::new()
        );
        // 挂在一个不认得的头底下（不是本文件的、也没从别处 `use`）⇒ 照样算。
        let unknown_head = file("fn f() { let _ = mcp_share::Seen::default(); }\n");
        assert_eq!(cross_refs(&[&unknown_head], &sel, &vocab).len(), 1);
        // 裸写、本文件没声明也没从别处 `use` ⇒ 照样算。
        let bare = file("fn f(s: Seen) {}\n");
        assert_eq!(cross_refs(&[&bare], &sel, &vocab).len(), 1);
        // 本文件有同名变体，同一份里挂在不认得的头底下的那一处照样算（本地名字只放过它自己那几处）。
        let own_and_theirs = file(
            "enum Change {\n    Seen(u8),\n}\nfn f() { let _ = mcp_share::Seen::default(); }\n",
        );
        assert_eq!(cross_refs(&[&own_and_theirs], &sel, &vocab).len(), 1);
        // 多行的元组变体：括号里那一行的类型名不是变体名。
        let vocab: BTreeSet<String> = ["Loaded".to_string()].into();
        let tuple =
            file("enum Change {\n    Seen(\n        Loaded,\n    ),\n}\nfn f(l: Loaded) {}\n");
        assert_eq!(cross_refs(&[&tuple], &sel, &vocab).len(), 1);
        // 枚举体里串里的花括号不打乱深度：出了枚举之后的顶层名字不算本文件的变体。
        let braces =
            file("enum Change {\n    #[serde(rename = \"{\")]\n    A,\n}\nLoaded::new();\n");
        assert_eq!(cross_refs(&[&braces], &sel, &vocab).len(), 1);
        // 本包自称（`accounts::…`，包根 `extern crate self as accounts;`）照样认得是对面那棵树；`as` 前后换行照样认别名。
        let own_alias = file("use accounts::relay::creds::Loaded;\nstruct S { l: Loaded }\n");
        assert!(!cross_refs(&[&own_alias], &sel, &vocab).is_empty());
        let wrapped =
            file("use crate::common::own_state::Loaded\n    as L;\nstruct S { l: L, m: Loaded }\n");
        assert_eq!(cross_refs(&[&wrapped], &sel, &vocab).len(), 1);
        // 本包惯用的 `crate::accounts::…` · 前导 `::` 的 `::accounts::…` 都解析到对面那棵树：路径命中，名字不算本地的。
        for body in [
            "use crate::accounts::relay::creds::Loaded;\nstruct S { l: Loaded }\n",
            "use ::accounts::relay::creds::Loaded;\nstruct S { l: Loaded }\n",
        ] {
            let hits = cross_refs(&[&file(body)], &sel, &vocab);
            assert!(
                hits.contains(
                    &"accounts/rotation/mod.rs: 路径 `accounts::relay::creds::Loaded`".to_string()
                ) && hits.contains(&"accounts/rotation/mod.rs: `Loaded` ×1".to_string()),
                "{body}: {hits:?}"
            );
        }
        // 行内的本包自称（连前导 `::` 的那一形）也走路径那一检。
        for body in [
            "fn f() { let _ = accounts::relay::creds::Loaded::default(); }\n",
            "fn f() { let _ = ::accounts::relay::creds::Loaded::default(); }\n",
        ] {
            assert!(
                cross_refs(&[&file(body)], &sel, &vocab).contains(
                    &"accounts/rotation/mod.rs: 路径 `accounts::relay::creds::Loaded::default`"
                        .to_string()
                ),
                "{body}"
            );
        }
        // `super` 退过包根的路径解析不了（不当成指向哪一处）。
        assert_eq!(
            resolve(&["accounts".to_string()], "super::super::manage::x"),
            None
        );
        // 串里的 `use …;` 不是一句 `use`：不绑名字，后面裸写的照样算。
        let in_str = file(
            "const S: &str = \"use crate::common::own_state::Loaded;\";\nfn f(l: Loaded) {}\n",
        );
        assert!(!cross_refs(&[&in_str], &sel, &vocab).is_empty());
    }

    /// 一份文件生产段里 `use` 从**别处**绑进来的名字：那一条路径不在 `to_mods` 那几棵树里（别的模块），
    /// 或解析不了（别的包）。这些名字在这份文件里指的是那一处，不是对面同名的那个类型。
    /// `use 甲::X as Y` 绑的是 `Y`、不是 `X`；`*` 不绑名字。
    fn bound_elsewhere(
        rel: &str,
        items: &[(String, String)],
        to_mods: &[Vec<String>],
    ) -> BTreeSet<String> {
        let file_mod = module_of_path(rel);
        items
            .iter()
            .filter(|(_, name)| !name.is_empty() && name != "*" && name != "self")
            .filter(|(path, _)| {
                !resolve(&file_mod, path)
                    .is_some_and(|abs| to_mods.iter().any(|m| abs.starts_with(m)))
            })
            .map(|(_, name)| name.clone())
            .collect()
    }

    /// 一行里括号（圆 · 方 · 花）开的减关的，串与字符字面量里的不算。
    fn bracket_delta(line: &str) -> i32 {
        let cs: Vec<char> = line.chars().collect();
        let (mut d, mut i, mut in_str) = (0i32, 0usize, false);
        while i < cs.len() {
            match cs[i] {
                '\\' if in_str => i += 1,
                '"' => in_str = !in_str,
                // 字符字面量 `'{'`：跳过（生命周期 `'a` 后面不跟 `'`，不进这一支）。
                '\'' if !in_str && cs.get(i + 2) == Some(&'\'') => i += 2,
                '(' | '[' | '{' if !in_str => d += 1,
                ')' | ']' | '}' if !in_str => d -= 1,
                _ => {}
            }
            i += 1;
        }
        d
    }

    /// 一份文件生产段里自己声明的名字：类型 · trait · 常量 · 静态量（[`declared_type_name`]），加上它自己枚举的变体
    /// （枚举体里第一层括号上、一行打头的那个名字；元组变体括号里那几行的类型不算）。
    fn declared_here(prod: &str) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        // 在一个枚举体里：几层括号深（进了枚举那一行的 `{` 算 1）。
        let mut in_enum: Option<i32> = None;
        for line in prod.lines() {
            let t = guard_core::strip_visibility(line.trim_start());
            match in_enum {
                None => {
                    out.extend(declared_type_name(line));
                    if t.starts_with("enum ") && t.contains('{') {
                        in_enum = Some(0);
                    }
                }
                Some(1) if !t.starts_with("//") && !t.starts_with("#[") => {
                    let name: String = t.chars().take_while(|c| is_ident(*c)).collect();
                    if !name.is_empty() {
                        out.insert(name);
                    }
                }
                Some(_) => {}
            }
            if let Some(d) = in_enum.as_mut() {
                *d += bracket_delta(line);
                if *d <= 0 {
                    in_enum = None;
                }
            }
        }
        out
    }

    /// `word` 在 `text` 里作为完整标识符、又该算对面的名字出现几次：
    /// 裸写的那一形，`word` 本身不在 `local` 里（本文件声明的 · 从别处 `use` 进来的）才算；
    /// `头::word` 那一形，头不是 `local` 里的名字、也不是 `Self` 才算（`Change::Seen` 是本地那个类型底下的同名项）。
    fn count_theirs(text: &str, word: &str, local: &BTreeSet<String>) -> usize {
        let mut n = 0usize;
        let mut from = 0usize;
        while let Some(at) = find_word(&text[from..], word) {
            let abs = from + at;
            let head = text[..abs].strip_suffix("::").map(|before| {
                let start = before
                    .char_indices()
                    .rev()
                    .take_while(|(_, c)| is_ident(*c))
                    .last()
                    .map_or(before.len(), |(i, _)| i);
                &before[start..]
            });
            let theirs = match head {
                Some(h) => h != "Self" && !local.contains(h),
                None => !local.contains(word),
            };
            if theirs {
                n += 1;
            }
            from = abs + word.len();
        }
        n
    }

    /// `from` 这批文件里，指向 `to_mod` 那棵模块树的路径 ＋ 点名 `to_vocab` 里那些词的地方。
    /// 词只在 `use` 那几句之外数（`use` 由路径那一检认），本地的名字照 [`count_theirs`]
    /// （本地 ＝ [`bound_elsewhere`] ∪ [`declared_here`]）。
    /// **纯函数**：正控喂合成文本，本体喂盘上的两块。
    fn cross_refs(
        from: &[&(String, String)],
        to_mods: &[Vec<String>],
        to_vocab: &BTreeSet<String>,
    ) -> Vec<String> {
        let mut out = Vec::new();
        for (rel, prod) in from {
            for abs in paths_in(rel, prod) {
                if to_mods.iter().any(|m| abs.starts_with(m)) {
                    out.push(format!("{rel}: 路径 `{}`", abs.join("::")));
                }
            }
            let (items, code) = use_items(prod);
            let mut local = bound_elsewhere(rel, &items, to_mods);
            local.extend(declared_here(&code));
            for w in to_vocab {
                let n = count_theirs(&code, w, &local);
                if n > 0 {
                    out.push(format!("{rel}: `{w}` ×{n}"));
                }
            }
        }
        out
    }

    /// ★★ 「账号就账号, 中转就中转」在账号域**内部**的那一半：给中转当上游选择的 `upstream/`
    /// 与账号库管理（`manage`）**两向零引用**。
    ///
    /// | 格 | 断言 | 反空真 |
    /// |---|---|---|
    /// | 人群 | 域根 = 上游选择根的上一级（现推）；上游选择之外那几份 ⇔ [`ACCOUNT_DOMAIN_OTHER_FILES`]，两向相等 | 两块各自非空 |
    /// | 域根 `mod.rs` | 生产段每一行都是 `pub mod …;`，条数 = 两块的模块数 | —— |
    /// | 账号库管理 → 上游选择 | 零命中（路径 ＋ 上游选择词表） | 同一个 `cross_refs` 喂合成文本必须命中 |
    /// | 上游选择 → 账号库管理 | 零命中（路径 ＋ 账号库管理词表） | 同上 |
    ///
    /// ⚠ 买不到：经第三处（比如 `main.rs`）把两块的值接到一起 —— 那是装配，不是互相认识。
    #[test]
    fn the_two_halves_of_the_account_domain_do_not_reference_each_other() {
        let files = crate_production();
        let sel_root = upstream_selection_root(&files);
        let sel_mod = module_of_dir(&sel_root);
        let domain_root = {
            let mut segs = module_of_path(&format!("{sel_root}mod.rs"));
            segs.pop();
            assert!(
                !segs.is_empty() && sel_mod.len() >= 2,
                "上游选择根 `{sel_root}` 没有上一级 —— 它不在任何账号域底下"
            );
            format!("{}/", segs.join("/"))
        };
        let domain_mod_rs = format!("{domain_root}mod.rs");
        let selection: Vec<&(String, String)> = files
            .iter()
            .filter(|(rel, _)| rel.starts_with(&sel_root))
            .collect();
        let others: Vec<&(String, String)> = files
            .iter()
            .filter(|(rel, _)| {
                rel.starts_with(&domain_root)
                    && !rel.starts_with(&sel_root)
                    && *rel != domain_mod_rs
            })
            .collect();

        // 人群：两向相等 ＋ 两块各自非空。
        let on_disk: BTreeSet<String> = others
            .iter()
            .map(|(rel, _)| rel[domain_root.len()..].to_string())
            .collect();
        let registered: BTreeSet<String> = ACCOUNT_DOMAIN_OTHER_FILES
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        assert_eq!(
            on_disk, registered,
            "账号域（根 `{domain_root}`）里上游选择之外的文件对不上登记 —— 加/减了就回来改 \
             `ACCOUNT_DOMAIN_OTHER_FILES`，并想清楚它属于哪一块"
        );
        assert!(
            !selection.is_empty() && !others.is_empty(),
            "有一块是空的 —— 下面的零命中在空转"
        );

        // 域根 `mod.rs` 只声明两块、不放代码。
        let hub = files
            .iter()
            .find(|(rel, _)| *rel == domain_mod_rs)
            .unwrap_or_else(|| panic!("扫不到账号域根 `{domain_mod_rs}`"));
        let all_lines: Vec<&str> = hub
            .1
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        // 挂判据的三行桩（`#[cfg(test)]` ＋ `#[path = …]` ＋ 私有的 `mod …;`）不是代码：中转宿主那几条引到账号域的判据挂在这里。
        // 包根的样板（账号域是独立的包 `backend-accounts`）也不是代码：开头那一段 `#![…]`（测试段放开）· `extern crate self as …;` ·
        // 每个依赖一行 `use backend_… ;` · 测试档的 `#[cfg(test)]` ＋ 一行 `use …;` 或 `#[used]` ＋ `static TEST_HOME …;`。
        let mut hub_lines: Vec<&str> = Vec::new();
        let mut i = 0;
        if all_lines.first().is_some_and(|l| l.starts_with("#![")) {
            while i < all_lines.len() && !all_lines[i].ends_with("]") {
                i += 1;
            }
            i += 1;
        }
        while i < all_lines.len() {
            let stub = all_lines[i] == "#[cfg(test)]"
                && all_lines
                    .get(i + 1)
                    .is_some_and(|l| l.starts_with("#[path = \""))
                && all_lines
                    .get(i + 2)
                    .is_some_and(|l| l.starts_with("mod ") && l.ends_with(';'));
            let test_use = all_lines[i] == "#[cfg(test)]"
                && all_lines
                    .get(i + 1)
                    .is_some_and(|l| l.starts_with("use ") && l.ends_with(';'));
            let test_home = all_lines[i] == "#[cfg(test)]"
                && all_lines.get(i + 1) == Some(&"#[used]")
                && all_lines
                    .get(i + 2)
                    .is_some_and(|l| l.starts_with("static TEST_HOME"));
            let package = all_lines[i].starts_with("extern crate self as ")
                || (all_lines[i].starts_with("use backend_") && all_lines[i].ends_with(';'));
            if stub || test_home {
                i += 3;
            } else if test_use {
                i += 2;
            } else if package {
                i += 1;
            } else {
                hub_lines.push(all_lines[i]);
                i += 1;
            }
        }
        // 块 = 域根底下的那一段模块名（`manage/…` 算一块，`quota/…` · `rotation/…` 各算一块）。
        let block_of = |rel: &str| {
            module_of_path(rel)
                .get(sel_mod.len() - 1)
                .cloned()
                .unwrap_or_default()
        };
        // 块数 = 上游选择那一块 ＋ 其余文件的块。
        let blocks: BTreeSet<String> = others.iter().map(|(rel, _)| block_of(rel)).collect();
        let want_mods = 1 + blocks.len();
        assert!(
            hub_lines.len() == want_mods && hub_lines.iter().all(|l| l.starts_with("pub mod ") && l.ends_with(';')),
            "账号域根 `{domain_mod_rs}` 的生产段应当恰好是 {want_mods} 行 `pub mod …;`，实得 {hub_lines:?} —— \
             放了代码它就成了两块共用的第三处"
        );

        // 账号库管理那一块与「给上游选择用」的那几块分开看。
        let services: Vec<&(String, String)> = others
            .iter()
            .copied()
            .filter(|(rel, _)| SERVICE_BLOCKS.contains(&block_of(rel).as_str()))
            .collect();
        let others: Vec<&(String, String)> = others
            .iter()
            .copied()
            .filter(|(rel, _)| !SERVICE_BLOCKS.contains(&block_of(rel).as_str()))
            .collect();
        assert!(
            !services.is_empty()
                && SERVICE_BLOCKS
                    .iter()
                    .all(|b| services.iter().any(|(rel, _)| block_of(rel) == *b)),
            "登记的服务块 {SERVICE_BLOCKS:?} 在盘上找不全 —— 表腐了"
        );

        // 两块的名字。`accounts` 是域名，两块都住在它底下 ⇒ 不作判据词（路径那一半已经分得开）。
        let mut sel_vocab = upstream_selection_vocabulary(&selection);
        sel_vocab.remove("accounts");
        // 上游选择自己的模块名（盘上现推）：账号库管理那一侧不许点它。中转那条（㈢）不收它 —— 见 `upstream_selection_vocabulary` 头注。
        let sel_mod_name = module_name_of_root(&sel_root);
        sel_vocab.insert(sel_mod_name.clone());
        let mut iso_vocab = upstream_selection_vocabulary(&others);
        iso_vocab.remove("accounts");
        let iso_mods: Vec<Vec<String>> =
            others.iter().map(|(rel, _)| module_of_path(rel)).collect();
        // 与后端顶层模块同名的文件名（`manage/wire.rs` 对 `crate::wire`）不进词表：那个词处处是顶层那一个；
        // 真引到账号库管理的那一份要写出路径（`manage::wire` / `use super::super::manage::wire`），由上面的路径那一检认。
        let tops = top_level_modules();
        for (rel, _) in &others {
            if let Some(stem) = module_of_path(rel).last() {
                if !tops.contains(stem) {
                    iso_vocab.insert(stem.clone());
                }
            }
        }
        assert!(
            sel_vocab.contains(&sel_mod_name)
                && sel_vocab.contains("Accounts")
                && iso_vocab.contains("manage"),
            "词表推空了：上游选择 {sel_vocab:?} · 账号库管理 {iso_vocab:?}"
        );

        // 正控：同一个 `cross_refs` 对合成文本必须命中（两个方向各一刀）。
        let fake_iso = (
            "accounts/manage/wire.rs".to_string(),
            "use crate::relay::Accounts;\n".to_string(),
        );
        let fake_l2 = (
            "accounts/relay/mod.rs".to_string(),
            "fn f() { super::manage::wire::run_change(&[]); }\n".to_string(),
        );
        // 两刀都要由路径那一检认出来（不只靠词表里的模块名撑着）。
        let by_path = |hits: Vec<String>| hits.iter().any(|h| h.contains(": 路径 `"));
        assert!(
            by_path(cross_refs(
                &[&fake_iso],
                std::slice::from_ref(&sel_mod),
                &sel_vocab
            )),
            "正控：账号库管理引上游选择没被路径认出来"
        );
        assert!(
            by_path(cross_refs(&[&fake_l2], &iso_mods, &iso_vocab)),
            "正控：上游选择引账号库管理没被路径认出来"
        );

        let fwd = cross_refs(&others, std::slice::from_ref(&sel_mod), &sel_vocab);
        assert!(
            fwd.is_empty(),
            "🔴 账号库管理那一块引用了中转的上游选择：\n  {}\n\
             用户逐字「账号就账号, 中转就中转」—— 账号域里给中转当上游选择的那一块，别的块不许认识它。",
            fwd.join("\n  ")
        );
        let back = cross_refs(&selection, &iso_mods, &iso_vocab);
        assert!(
            back.is_empty(),
            "🔴 中转的上游选择引用了账号库管理那一块：\n  {}",
            back.join("\n  ")
        );
        // 服务块：不许引上游选择（依赖方向只许上游选择 → 它们），也不许引账号库管理（不给上游选择留绕过去的路）。
        let up = cross_refs(&services, std::slice::from_ref(&sel_mod), &sel_vocab);
        assert!(
            up.is_empty(),
            "🔴 账号域的服务块引用了上游选择：\n  {}",
            up.join("\n  ")
        );
        let side = cross_refs(&services, &iso_mods, &iso_vocab);
        assert!(
            side.is_empty(),
            "🔴 账号域的服务块引用了账号库管理：\n  {}",
            side.join("\n  ")
        );
    }
}
