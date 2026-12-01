//! 帧面宿主：改账号库的那几条 typed 命令（`accounts-*`，本体 `accounts::manage::wire`）＋ 两步装配 ——
//! ① 建 API 号 ⇒ key 写进这台的 apikey 表（`accounts::relay::file_face`，与 `apikey-key-set` 同一个写口）；
//!    删号 ⇒ 表里这个号那一行跟着清掉、回滚 ⇒ 放回去（那两步由执行器排进同一份备份，写的仍是表自己那一口）；
//! ② 建号 / 删号 ⇒ 用户的配置文件不动；`<名>cc` · `<名>cct` · `<名>cch` 是内置的、照账号表现算（`control::sessions::launch::aliases::accounts`），
//!    这一下只照合并后的清单重生成别名文件与链接（`control::sessions::launch::aliases::regenerate_via`），说出多了 / 少了 / 被用户那段盖着的那几条；
//! ③ 账号库改过之后 ⇒ 各号共用的用户级 MCP 同步一趟（`accounts::manage::mcp_share_exec`），并让监听器的名单跟上；
//! ④ 删号 ⇒ 各份轮换策略的号列表里摘掉它（`accounts::rotation::setup::shelf::unlist`，只重写头），这台偏好里它的默认模型那一条也删掉（`machine_prefs::answer_set_in`）。
//! 各号共用的 MCP 那几条（`accounts-mcp-*`）也从这里进。
//! 两块互不认识，接在这里（`accounts/mod.rs` 头注：账号库与上游选择零引用）。

use crate::common::door::Door;
use crate::common::said::IntoNote as _;
use crate::common::said::Said;
use crate::wire::typed::{self, Command, Files, NoArgs};
use backend_accounts::manage::{mcp_share_exec, mcp_share_watch, wire};
use backend_accounts::relay::file_face;
use backend_control::sessions::public::aliases::accounts as acct_aliases;
use backend_control::sessions::public::aliases::{self, RegenErr};
use cmd_wire::accounts::{
    AccountAddArgs, AccountChange, AccountInitArgs, AccountKind, AccountLoginCmd,
    AccountMcpNameArgs, AccountMcpPickArgs, AccountMcpSyncArgs, AccountMcpView, AccountNameArgs,
    AccountRemoveArgs, AccountRepairArgs, AccountRollbackArgs, AliasChange, VerifyReport,
};
use copy_core::copy_text;
use serde_json::{json, Value};
use std::path::PathBuf;

/// 这台 key 表的几口，由门递进来（生产：`stream/inbound/` 递 `file_face` 那几个；判据给落在临时目录上的那一份）。
pub struct KeyDoor<'a> {
    /// 写一个号的 key（同 `apikey-key-set`）。
    pub set: &'a dyn Fn(&file_face::KeySetReq) -> Result<file_face::KeySet, Said>,
    /// 摘掉一个号那一行（`{configDir}`）。
    pub drop: &'a dyn Fn(&Value) -> file_face::FileFaceAnswer,
    /// 从备份那一份放回一个号那一行（`{configDir, from}`）。
    pub restore: &'a dyn Fn(&Value) -> file_face::FileFaceAnswer,
    /// 那份表在哪。
    pub path: &'a dyn Fn() -> Result<PathBuf, String>,
}

/// 改账号库那几条的本体（入参已由 typed 那一处收好）。key 表那几口由门递进来（[`KeyDoor`]）；
/// `unlist`：一个号从账号表里没了（删号 · 回滚掉它）⇒ 跟着收拾它留下的（各份策略的号列表 · 默认模型那一条），回收拾不成的那几句。
pub(crate) fn change(
    d: &dyn Door,
    req: wire::Request,
    keys: &KeyDoor,
    unlist: &dyn Fn(&str) -> Vec<String>,
) -> Result<AccountChange, Said> {
    let key = match &req {
        // 预演不带 key（界面填表时每改一格问一次，明文不必跟着走），地址照样判：界面只交原样打的字、只画这里拒的那一句。
        wire::Request::Add(a) if a.kind == AccountKind::ApiKey && a.dry_run == Some(true) => {
            base_url_usable(a.base_url.as_deref())?;
            None
        }
        // 真建号之前先判 key 与地址写不写得进去，不然号建好了、key 却落不下。
        wire::Request::Add(a) if a.kind == AccountKind::ApiKey => {
            let k = a
                .key
                .clone()
                .map(creds_core::SecretKey::new)
                .filter(creds_core::SecretKey::is_configured);
            let style = file_face::auth_style_of(a.auth_style);
            file_face::check_inputs(
                k.as_ref(),
                style,
                file_face::Was::default(),
                a.base_url.as_deref(),
            )?;
            Some(file_face::KeySetReq {
                config_dir: String::new(),
                key: k,
                base_url: a.base_url.clone(),
                auth_style: a.auth_style,
                models: a.models.clone(),
            })
        }
        _ => None,
    };
    // 删号 · 回滚才碰 key 表那一行：先读表里有哪几个号（读不了 ⇒ 删号那一趟不清它、说一句）。
    let mut unreadable = None;
    let table = match &req {
        wire::Request::Remove(_) | wire::Request::Rollback(_) => match (keys.path)() {
            Ok(p) => match file_face::account_ids_at(&p) {
                Ok(ids) => Some((p.display().to_string(), ids)),
                Err(e) => {
                    unreadable = Some(copy_text("beAcctFace.key.unreadable", &[("why", &e)]));
                    None
                }
            },
            Err(_) => None,
        },
        _ => None,
    };
    let drop = |dir: &str| {
        (keys.drop)(&json!({ "configDir": dir }))
            .map(|_| ())
            .map_err(Said::into_note)
    };
    let restore = |dir: &str, from: &str| {
        (keys.restore)(&json!({ "configDir": dir, "from": from }))
            .map(|_| ())
            .map_err(Said::into_note)
    };
    // 备份那一行与摘那一行照同一份表（`KeyTable.path` 那一份）。
    let table_path = table.as_ref().map(|(p, _)| std::path::PathBuf::from(p));
    let row = |dir: &str| match &table_path {
        Some(p) => file_face::one_row_text(p, dir).map_err(Said::into_note),
        None => Ok(None),
    };
    let kt = table.map(|(path, ids)| wire::KeyTable {
        path,
        ids,
        row: &row,
        drop: &drop,
        restore: &restore,
    });
    // 这台此刻的会话（判活与归号住观测侧）：修复不从有活会话的号里挪实体。
    let live = || {
        let home = crate::agents::local_homes();
        backend_accounts::manage::library::session_accounts_here(&home)
            .into_iter()
            .map(|r| wire::LiveSession {
                alive: r.alive,
                bare: r.bare,
                config_dir: r.config_dir,
            })
            .collect()
    };
    let done = wire::run_change(d, &req, kt.as_ref(), &live)?;
    let mut change = done.change;
    if let (Some(note), wire::Request::Remove(_)) = (unreadable, &req) {
        change.notes.push(note);
    }
    if change.applied {
        if let (Some(req), Some(acct)) = (key, change.account.clone()) {
            put_key(
                &mut change,
                keys.set,
                file_face::KeySetReq {
                    config_dir: acct.config_dir,
                    ..req
                },
            );
        }
    }
    for ev in &done.alias_events {
        if let wire::AliasEvent::Removed(owner) = ev {
            change.notes.extend(unlist(&owner.name));
        }
    }
    if !done.alias_events.is_empty() {
        let (a, rewrote) = regen_aliases(d, &done.alias_events);
        change.aliases = vec![a];
        // 别名文件真改了 ⇒ 已开着的终端要重读它（启动文件只在启动时读一次）；链接那几条马上就能用，不用重读。
        for path in rewrote {
            change.notes.push(aliases::reload_hint(&path));
        }
    }
    if change.applied {
        sync_mcp(d, &mut change);
    }
    Ok(change)
}

crate::wire::typed::codes! {
    /// `apikey-key-set` 的码。
    pub enum KeySetErr {
        /// 现有文件解析不了：拒绝、不覆盖。
        BadFile = "bad_file",
        /// 读写盘没成 · 推不出那份文件在哪。
        IoFailed = "io_failed",
    }
}

/// `apikey-key-set`：给一个账号写 key，写完读回（本体 `accounts/relay/file_face.rs`；同步文件 I/O ⇒ 阻塞档；写经分派那一层递的写句柄）。
pub struct ApikeyKeySet;

impl crate::wire::typed::Command for ApikeyKeySet {
    const NAME: &'static str = "apikey-key-set";
    type Req = file_face::KeySetReq;
    type Reply = ();
    type Err = KeySetErr;
}

impl crate::wire::typed::Handle for ApikeyKeySet {
    type Needs = crate::wire::typed::needs::Own;
    async fn run(
        req: file_face::KeySetReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<(), KeySetErr> {
        key_set_for_dir(&req, &cx.needs)
            .map(|_| ())
            .map_err(|f| crate::wire::typed::of_fail(f, KeySetErr::IoFailed))
    }
}

/// 改账号库那几条递给本体的 key 表几口：写 key · 删号清那一行 · 回滚放回去 · 表在哪。
/// 那份表（上游选择自己的状态）写经分派那一层递进来的写句柄。
fn with_account_keys<R>(own: &crate::platform::Own, f: impl FnOnce(&KeyDoor<'_>) -> R) -> R {
    let set = |a: &file_face::KeySetReq| key_set_for_dir(a, own);
    let drop = |a: &Value| file_face::answer_drop(a, own);
    let restore = |a: &Value| file_face::answer_restore(a, own);
    f(&KeyDoor {
        set: &set,
        drop: &drop,
        restore: &restore,
        path: &file_face::machine_path,
    })
}

typed::codes! {
    /// 改账号库那几条（init · add · remove · set-default · repair · rollback）可能回的码。
    pub enum ChangeErr {
        /// 读写盘没成（原话里是系统那一句）。
        IoFailed = "io_failed",
        /// 这台还没建账号库。
        NotEnabled = "not_enabled",
        /// 这一趟不能做（重名 · 保留名 · 不认识的号 · 凭据源不对 …）。
        Refused = "refused",
        /// 这台做不了多账号。
        Unsupported = "unsupported",
    }
}

typed::codes! {
    /// `accounts-verify` 可能回的码。
    pub enum VerifyErr {
        IoFailed = "io_failed",
        Unsupported = "unsupported",
    }
}

typed::codes! {
    /// `accounts-login-cmd` 可能回的码。
    pub enum LoginCmdErr {
        IoFailed = "io_failed",
        /// 不认识这个号。
        Refused = "refused",
        Unsupported = "unsupported",
    }
}

typed::codes! {
    /// `accounts-mcp-read` · `accounts-mcp-sync` 可能回的码。
    pub enum McpErr {
        IoFailed = "io_failed",
        /// 停着同步时不许挑 · 这台没有账号库 …
        Refused = "refused",
    }
}

typed::codes! {
    /// `accounts-mcp-remove` · `accounts-mcp-pick` 可能回的码。
    pub enum McpEditErr {
        IoFailed = "io_failed",
        /// 共享集合里与哪个号里都没有这一条。
        NotFound = "not_found",
        Refused = "refused",
    }
}

/// 改账号库那几条共用的一段：交给本体，下层的失败收进 [`ChangeErr`]。
fn change_with(
    files: Files,
    own: &crate::platform::Own,
    req: wire::Request,
) -> Result<AccountChange, ChangeErr> {
    // 号没了 ⇒ 各份策略的号列表里摘掉它 ＋ 这台偏好里它的默认模型那一条删掉（两句都进回包的提示）。
    let home = crate::platform::paths::home_dir();
    let gone = |name: &str| {
        let mut notes = backend_accounts::rotation::setup::shelf::unlist(own, name);
        notes.extend(forget_model_in(home.as_deref(), own, name));
        notes
    };
    with_account_keys(own, |keys| change(files, req, keys, &gone))
        .map_err(|f| typed::of_fail(f, ChangeErr::IoFailed))
}

/// 号没了 ⇒ 这台偏好里那个号的默认模型那一条删掉（入参同 `prefs-set {models: {号: null}}`，写口只那一处 `machine_prefs::answer_set_in`）。
/// 删不掉（家说不出 · 那份读不懂 · 写没成）⇒ 那一句（号已经删了，不挡这一趟）；删掉了 · 本来就没记 ⇒ 空。
fn forget_model_in(
    home: Option<&std::path::Path>,
    own: &crate::platform::Own,
    name: &str,
) -> Vec<String> {
    use crate::common::machine_prefs::Loaded;
    use crate::control::machine_prefs::{answer_set_in, read_at, PrefsSet, PrefsSetErr};
    // 偏好里本来没记这个号 ⇒ 一个字节不写（不为删号新建一份偏好、不整份重写）；读不懂的照样交写口，由它照实拒。
    if let Some(p) = home.map(crate::common::machine_prefs::path_in) {
        match read_at(&p) {
            Loaded::Absent => return Vec::new(),
            Loaded::Present(prefs) if !prefs.models.contains_key(name) => return Vec::new(),
            _ => {}
        }
    }
    let req: PrefsSet = match serde_json::from_value(json!({ "models": { name: null } })) {
        Ok(r) => r,
        Err(e) => return vec![forget_failed(name, &e.to_string())],
    };
    match answer_set_in(home, own, &req) {
        Ok(_) => Vec::new(),
        Err(PrefsSetErr::BadArgs(s) | PrefsSetErr::Unreadable(s) | PrefsSetErr::IoFailed(s)) => {
            vec![forget_failed(name, &s.into_note())]
        }
    }
}

fn forget_failed(name: &str, why: &str) -> String {
    copy_text(
        "beAcctFace.prefs.forgetFailed",
        &[("name", name), ("why", why)],
    )
}

/// `accounts-init`：建账号库，把这台现在登录的那个身份收成默认号。
pub struct AccountsInit;

impl Command for AccountsInit {
    const NAME: &'static str = "accounts-init";
    type Req = AccountInitArgs;
    type Reply = AccountChange;
    type Err = ChangeErr;
}

impl crate::wire::typed::Handle for AccountsInit {
    type Needs = crate::wire::typed::needs::FilesOwn;
    fn run(
        req: AccountInitArgs,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<AccountChange, ChangeErr>> + Send + 'static {
        let (_cx, needs) = cx.split();
        async move {
            let (files, own) = (needs.0, &needs.1);

            change_with(files, own, wire::Request::Init(req))
        }
    }
}

/// `accounts-add`：新建一个号（订阅号可导入凭据；API 号的 key 写进这台的 key 表）。
pub struct AccountsAdd;

impl Command for AccountsAdd {
    const NAME: &'static str = "accounts-add";
    type Req = AccountAddArgs;
    type Reply = AccountChange;
    type Err = ChangeErr;
}

impl crate::wire::typed::Handle for AccountsAdd {
    type Needs = crate::wire::typed::needs::FilesOwn;
    fn run(
        req: AccountAddArgs,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<AccountChange, ChangeErr>> + Send + 'static {
        let (_cx, needs) = cx.split();
        async move {
            let (files, own) = (needs.0, &needs.1);

            change_with(files, own, wire::Request::Add(req))
        }
    }
}

/// `accounts-remove`：删一个号。
pub struct AccountsRemove;

impl Command for AccountsRemove {
    const NAME: &'static str = "accounts-remove";
    type Req = AccountRemoveArgs;
    type Reply = AccountChange;
    type Err = ChangeErr;
}

impl crate::wire::typed::Handle for AccountsRemove {
    type Needs = crate::wire::typed::needs::FilesOwn;
    fn run(
        req: AccountRemoveArgs,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<AccountChange, ChangeErr>> + Send + 'static {
        let (_cx, needs) = cx.split();
        async move {
            let (files, own) = (needs.0, &needs.1);

            change_with(files, own, wire::Request::Remove(req))
        }
    }
}

/// `accounts-set-default`：设默认号。
pub struct AccountsSetDefault;

impl Command for AccountsSetDefault {
    const NAME: &'static str = "accounts-set-default";
    type Req = AccountNameArgs;
    type Reply = AccountChange;
    type Err = ChangeErr;
}

impl crate::wire::typed::Handle for AccountsSetDefault {
    type Needs = crate::wire::typed::needs::FilesOwn;
    fn run(
        req: AccountNameArgs,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<AccountChange, ChangeErr>> + Send + 'static {
        let (_cx, needs) = cx.split();
        async move {
            let (files, own) = (needs.0, &needs.1);

            change_with(files, own, wire::Request::SetDefault(req))
        }
    }
}

/// `accounts-repair`：修复账号库（幂等）。
pub struct AccountsRepair;

impl Command for AccountsRepair {
    const NAME: &'static str = "accounts-repair";
    type Req = AccountRepairArgs;
    type Reply = AccountChange;
    type Err = ChangeErr;
}

impl crate::wire::typed::Handle for AccountsRepair {
    type Needs = crate::wire::typed::needs::FilesOwn;
    fn run(
        req: AccountRepairArgs,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<AccountChange, ChangeErr>> + Send + 'static {
        let (_cx, needs) = cx.split();
        async move {
            let (files, own) = (needs.0, &needs.1);

            change_with(files, own, wire::Request::Repair(req))
        }
    }
}

/// `accounts-rollback`：按一份备份还原。
pub struct AccountsRollback;

impl Command for AccountsRollback {
    const NAME: &'static str = "accounts-rollback";
    type Req = AccountRollbackArgs;
    type Reply = AccountChange;
    type Err = ChangeErr;
}

impl crate::wire::typed::Handle for AccountsRollback {
    type Needs = crate::wire::typed::needs::FilesOwn;
    fn run(
        req: AccountRollbackArgs,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<AccountChange, ChangeErr>> + Send + 'static {
        let (_cx, needs) = cx.split();
        async move {
            let (files, own) = (needs.0, &needs.1);

            change_with(files, own, wire::Request::Rollback(req))
        }
    }
}

/// `accounts-verify`：只读 —— 把链接 · 权限 · 邮箱逐项核一遍，盘上不动（缺链照报，补链走 `accounts-repair`）。
pub struct AccountsVerify;

impl Command for AccountsVerify {
    const NAME: &'static str = "accounts-verify";
    const TAKES_INPUT: bool = false;
    type Req = NoArgs;
    type Reply = VerifyReport;
    type Err = VerifyErr;
}

impl crate::wire::typed::Handle for AccountsVerify {
    type Needs = crate::wire::typed::needs::Files;
    fn run(
        _req: NoArgs,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<VerifyReport, VerifyErr>> + Send + 'static {
        let (_cx, files) = cx.split();
        async move { wire::run_verify(files).map_err(|f| typed::of_fail(f, VerifyErr::IoFailed)) }
    }
}

/// `accounts-login-cmd`：在终端里登录一个号的那一行（「⋯」里的逃生口用）。
pub struct AccountsLoginCmd;

impl Command for AccountsLoginCmd {
    const NAME: &'static str = "accounts-login-cmd";
    type Req = AccountNameArgs;
    type Reply = AccountLoginCmd;
    type Err = LoginCmdErr;
}

impl crate::wire::typed::Handle for AccountsLoginCmd {
    type Needs = crate::wire::typed::needs::FilesOwn;
    fn run(
        req: AccountNameArgs,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<AccountLoginCmd, LoginCmdErr>> + Send + 'static
    {
        let (_cx, needs) = cx.split();
        async move {
            let (files, _own) = (needs.0, &needs.1);

            wire::run_login_cmd(files, &req).map_err(|f| typed::of_fail(f, LoginCmdErr::IoFailed))
        }
    }
}

/// `accounts-mcp-read`：这台各号共用的用户级 MCP 此刻的样子（只读）。
pub struct AccountsMcpRead;

impl Command for AccountsMcpRead {
    const NAME: &'static str = "accounts-mcp-read";
    const TAKES_INPUT: bool = false;
    type Req = NoArgs;
    type Reply = AccountMcpView;
    type Err = McpErr;
}

impl crate::wire::typed::Handle for AccountsMcpRead {
    type Needs = crate::wire::typed::needs::FilesOwn;
    fn run(
        _req: NoArgs,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<AccountMcpView, McpErr>> + Send + 'static {
        let (_cx, needs) = cx.split();
        async move {
            let (files, _own) = (needs.0, &needs.1);

            mcp_share_exec::read(files).map_err(|f| typed::of_fail(f, McpErr::IoFailed))
        }
    }
}

/// `accounts-mcp-remove`：从各号共用的用户级 MCP 里删一条（所有号一起撤）。
pub struct AccountsMcpRemove;

impl Command for AccountsMcpRemove {
    const NAME: &'static str = "accounts-mcp-remove";
    type Req = AccountMcpNameArgs;
    type Reply = AccountMcpView;
    type Err = McpEditErr;
}

impl crate::wire::typed::Handle for AccountsMcpRemove {
    type Needs = crate::wire::typed::needs::FilesOwn;
    fn run(
        req: AccountMcpNameArgs,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<AccountMcpView, McpEditErr>> + Send + 'static
    {
        let (_cx, needs) = cx.split();
        async move {
            let (files, _own) = (needs.0, &needs.1);

            mcp_share_exec::remove(files, &req.name, req.agent.as_deref())
                .map_err(|f| typed::of_fail(f, McpEditErr::IoFailed))
        }
    }
}

/// `accounts-mcp-pick`：两边都改了的那一条用哪一版。
pub struct AccountsMcpPick;

impl Command for AccountsMcpPick {
    const NAME: &'static str = "accounts-mcp-pick";
    type Req = AccountMcpPickArgs;
    type Reply = AccountMcpView;
    type Err = McpEditErr;
}

impl crate::wire::typed::Handle for AccountsMcpPick {
    type Needs = crate::wire::typed::needs::FilesOwn;
    fn run(
        req: AccountMcpPickArgs,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<AccountMcpView, McpEditErr>> + Send + 'static
    {
        let (_cx, needs) = cx.split();
        async move {
            let (files, _own) = (needs.0, &needs.1);

            mcp_share_exec::pick(files, &req.name, req.from.as_deref(), req.agent.as_deref())
                .map_err(|f| typed::of_fail(f, McpEditErr::IoFailed))
        }
    }
}

/// `accounts-mcp-sync`：停 / 开各号之间同步用户级 MCP。
pub struct AccountsMcpSync;

impl Command for AccountsMcpSync {
    const NAME: &'static str = "accounts-mcp-sync";
    type Req = AccountMcpSyncArgs;
    type Reply = AccountMcpView;
    type Err = McpErr;
}

impl crate::wire::typed::Handle for AccountsMcpSync {
    type Needs = crate::wire::typed::needs::FilesOwn;
    fn run(
        req: AccountMcpSyncArgs,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<AccountMcpView, McpErr>> + Send + 'static {
        let (_cx, needs) = cx.split();
        async move {
            let (files, _own) = (needs.0, &needs.1);

            mcp_share_exec::set_sync(files, req.on).map_err(|f| typed::of_fail(f, McpErr::IoFailed))
        }
    }
}

/// 账号库改过之后（建库 · 加号 · 删号 …）各号共用的用户级 MCP 跟着同步一趟，监听器的名单也跟上（新建的目录此前没被盯着）。
/// 同步没做成不挡这一趟改动，说一句。
fn sync_mcp(d: &dyn Door, change: &mut AccountChange) {
    match mcp_share_exec::sync(d) {
        Ok(v) => {
            if !v.changed.is_empty() {
                change.notes.push(copy_text(
                    "beAcctFace.mcp.synced",
                    &[("accounts", &v.changed.join(&copy_text("kit.text.sep", &[])))],
                ));
            }
            change.notes.extend(v.notes);
            if !v.conflicts.is_empty() {
                let names: Vec<&str> = v.conflicts.iter().map(|c| c.name.as_str()).collect();
                change.notes.push(copy_text(
                    "beAcctFace.mcp.conflicts",
                    &[("names", &names.join(&copy_text("kit.text.sep", &[])))],
                ));
            }
        }
        Err(f) => change.notes.push(copy_text(
            "beAcctFace.mcp.failed",
            &[("why", &f.into_note())],
        )),
    }
    mcp_share_watch::kick();
}

/// 预演那一趟的地址：留空 = 默认上游；给了就过写口 · 装表同一个谓词（`table::base_if_usable`），理由是它说的那一句。
fn base_url_usable(base_url: Option<&str>) -> Result<(), Said> {
    match base_url.map(str::trim).filter(|u| !u.is_empty()) {
        Some(url) => backend_accounts::relay::table::base_if_usable(url)
            .map(|_| ())
            .map_err(|why| crate::common::said::Said::new("bad_args", why.to_string())),
        None => Ok(()),
    }
}

fn put_key(
    change: &mut AccountChange,
    key_set: &dyn Fn(&file_face::KeySetReq) -> Result<file_face::KeySet, Said>,
    req: file_face::KeySetReq,
) {
    match key_set(&req) {
        Ok(v) => change.key_masked = v.masked,
        Err(f) => {
            change.key_problem = Some(copy_text(
                "beAcctFace.key.notSaved",
                &[("why", &f.into_note())],
            ))
        }
    }
}

/// 建号 / 删号那一刻：用户的配置文件一个字节不动，照合并后的清单（内置那几段跟着账号表变）重生成别名文件与链接（`aliases::regenerate_via`）。
/// 配置文件整份写坏了 ⇒ 不重生成，说一句。回：这一趟的结局 ＋ 动了的别名文件。
fn regen_aliases(d: &dyn Door, events: &[wire::AliasEvent]) -> (AliasChange, Vec<String>) {
    let tmux = aliases::builtin_tmux();
    match aliases::regenerate_via(d) {
        Ok(r) => {
            // 「同名」照这台那种 shell 的规矩（与合清单那一处同一条）。
            let find = |n: &str| {
                r.book
                    .profiles
                    .iter()
                    .find(|p| aliases::same_name_here(&p.name, n))
            };
            let (mut added, mut removed, mut skipped) = (Vec::new(), Vec::new(), Vec::new());
            for ev in events {
                match ev {
                    wire::AliasEvent::Added(acc) => {
                        for n in acct_aliases::names_of(acc, tmux) {
                            match find(&n) {
                                Some(p) if p.builtin => added.push(n),
                                Some(_) => skipped.push(n),
                                None => {}
                            }
                        }
                    }
                    wire::AliasEvent::Removed(acc) => removed.extend(
                        acct_aliases::names_of(acc, tmux)
                            .into_iter()
                            .filter(|n| find(n).is_none()),
                    ),
                }
            }
            let change = AliasChange {
                path: r.path,
                changed: r.changed,
                added,
                removed,
                skipped,
                note: None,
            };
            (change, r.rewrote)
        }
        Err(RegenErr::Unparsed { path, n }) => (
            AliasChange {
                note: Some(copy_text(
                    "beAcctFace.aliases.unparsed",
                    &[("path", &path), ("n", &n.to_string())],
                )),
                path,
                changed: false,
                added: Vec::new(),
                removed: Vec::new(),
                skipped: Vec::new(),
            },
            Vec::new(),
        ),
        Err(RegenErr::Failed(e)) => (
            AliasChange {
                path: aliases_path_hint(d),
                changed: false,
                added: Vec::new(),
                removed: Vec::new(),
                skipped: Vec::new(),
                note: Some(copy_text("beAcctFace.aliases.writeFailed", &[("why", &e)])),
            },
            Vec::new(),
        ),
    }
}
/// 写没成时说是哪一份（家目录都问不到 ⇒ 空串）。
fn aliases_path_hint(d: &dyn Door) -> String {
    crate::common::door::home(d)
        .ok()
        .and_then(|h| aliases::profiles_file(&h).ok())
        .unwrap_or_default()
}

// 按名字跑一条：本宿主的判据与主 crate 里别族的判据（MCP 共用 · 信任共用 · 登录 MCP）借它搭夹具。
#[cfg(any(test, feature = "test-support"))]
#[path = "../../../../tests/backend/faces/accounts/accounts_face_support.rs"]
pub mod test_support;

#[cfg(test)]
#[path = "../../../../tests/backend/faces/accounts/accounts_face_tests.rs"]
mod tests;

/// 这个号目录是这台账号库里哪一家的哪个号：（那一家的线上 kind, 账号 0 ⇒ 它的家）。写 key 照那一家的「key 怎么存」写进它那一格，
/// 账号 0 写那一家真读的那一份（Claude Code：`$HOME/.claude.json`）。认不出 ⇒ 照实拒（[`key_set_for_dir`]），不当成哪一家写。
pub(crate) fn account_of_dir(
    home: &std::path::Path,
    config_dir: &str,
) -> Option<(&'static str, Option<PathBuf>)> {
    let book = backend_accounts::manage::scan::book_at(home)?;
    book.accounts.iter().find_map(|m| {
        let kind = crate::agents::account_kind(m.agent.as_deref())?;
        match m.config_dir.as_deref() {
            Some(d) => (d == config_dir).then_some((kind, None)),
            None => {
                let root = (crate::agents::accounts_face_among(crate::agents::REGISTRY, kind)?
                    .shared_root)(home);
                (root.as_path() == std::path::Path::new(config_dir))
                    .then(|| (kind, Some(home.to_path_buf())))
            }
        }
    })
}

/// 写一个号的 key（`apikey-key-set` · 建 API 号那一趟同一口）：号目录照这台账号库认出是哪一家的哪个号（[`account_of_dir`]），
/// 认不出 ⇒ 拒、一个字节不写。
fn key_set_for_dir(
    req: &file_face::KeySetReq,
    own: &crate::platform::Own,
) -> Result<file_face::KeySet, Said> {
    let home = crate::platform::paths::home_dir();
    match home
        .as_deref()
        .and_then(|h| account_of_dir(h, &req.config_dir))
    {
        Some((kind, base)) => file_face::answer_set(req, own, kind, base.as_deref()),
        None => Err(Said::new(
            "bad_args",
            copy_text(
                "beAcctFace.key.unknownDir",
                &[("dir", req.config_dir.as_str())],
            ),
        )),
    }
}
