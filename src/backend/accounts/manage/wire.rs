//! **命令那一层**：入参（`cmd_wire::accounts`，typed 那一处已严格收好）→ 读快照 → 算计划 → 预演就交出那几步、否则交执行器落盘。
//! 帧面宿主（`faces/accounts/accounts_face.rs`）在这之上接 apikey 表与别名文件那两步。

pub use super::exec::KeyTable;
use super::exec::{self, Applied};
use super::layout::{self, AddIntent, Plan};
use super::scan::{self, is_under, join, KeyRows, Snapshot};
use crate::common::door::Door;
use crate::common::said::Said;
use cmd_wire::accounts::{
    AccountAddArgs, AccountChange, AccountInitArgs, AccountKind, AccountLoginCmd, AccountNameArgs,
    AccountRef, AccountRemoveArgs, AccountRepairArgs, AccountRollbackArgs, VerifyReport,
};
use copy_core::copy_text;

/// 一条改动请求（入参已由 typed 那一处按线上形状收好）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Init(AccountInitArgs),
    Add(AccountAddArgs),
    Remove(AccountRemoveArgs),
    SetDefault(AccountNameArgs),
    Repair(AccountRepairArgs),
    Rollback(AccountRollbackArgs),
}

fn bad(detail: &str) -> Said {
    crate::common::said::Said::new("bad_args", crate::common::contract::malformed_said(detail))
}

/// 这台做不做得了多账号（不做 ⇒ `unsupported`）。
fn supported() -> Result<(), Said> {
    if let Some(said) = crate::platform::acct_view::unsupported_said() {
        return Err(crate::common::said::Said::new("unsupported", said));
    }
    match layout::face() {
        Some(_) => Ok(()),
        None => Err(crate::common::said::Said::new(
            "unsupported",
            copy_text(
                "beAcctWire.platform.unsupported",
                &[("os", std::env::consts::OS)],
            ),
        )),
    }
}

fn home_of(d: &dyn Door) -> Result<String, Said> {
    scan::home(d).map_err(|e| e.recoded("io_failed"))
}

/// 账号库在就拿它那把锁（读 → 改 → 写这一整趟里别的后端进程进不来）；还没建 ⇒ 没东西可锁（写清单那一下的比对兜底）。
#[expect(
    clippy::disallowed_methods,
    reason = "账号库的读—改—写（读清单与各号目录 → 算计划 → 经文件管理面落盘）：本机常驻后端与一次性 CLI 同时改，后写的会把先写的那个号从清单里抹掉。锁的是账号库目录本身"
)]
fn lock(home: &str) -> Result<Option<crate::platform::lock::DirLock>, Said> {
    let accts = scan::accts_root(home);
    if scan::item_at(&accts).exists() {
        crate::platform::lock::hold(std::path::Path::new(&accts))
            .map(Some)
            .map_err(|e| crate::common::said::Said::new("io_failed", e))
    } else {
        Ok(None)
    }
}

/// 账号表里一个号增 / 减那一刻要对别名清单做的事（清单只跟着它走）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AliasEvent {
    Added(super::aliases::AliasOwner),
    Removed(super::aliases::AliasOwner),
}

/// 一趟改动的结局（帧面宿主据 `alias_events` 决定要不要改别名文件）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Done {
    pub change: AccountChange,
    /// 真建了 / 删了号 ⇒ 那几件（回滚按前后账号表之差算）；预演 / 计划为空 / 别的命令 ⇒ 空。
    pub alias_events: Vec<AliasEvent>,
}

fn names_of(m: Option<&super::model::Manifest>) -> Vec<super::aliases::AliasOwner> {
    m.map(|m| m.managed().map(super::aliases::AliasOwner::of).collect())
        .unwrap_or_default()
}

/// 清单只跟着账号表里号的增减走：前后账号表之差 ⇒ 消失的号按删号、新出现的号按建号（建号 · 删号 · 回滚都是它的特例）。
fn alias_events(
    before: &[super::aliases::AliasOwner],
    after: &[super::aliases::AliasOwner],
) -> Vec<AliasEvent> {
    // 号按名字认（号名在清单里唯一）：同一个号只是家那一格的写法变了，不算删了又建。
    let has = |t: &[super::aliases::AliasOwner], n: &super::aliases::AliasOwner| {
        t.iter().any(|o| o.name == n.name)
    };
    before
        .iter()
        .filter(|n| !has(after, n))
        .map(|n| AliasEvent::Removed(n.clone()))
        .chain(
            after
                .iter()
                .filter(|n| !has(before, n))
                .map(|n| AliasEvent::Added(n.clone())),
        )
        .collect()
}

/// 一条会话里账号库要的那三格。判活与「会话归哪个号」住观测侧，门面层读好、折成这一形交进来（账号域不认观测侧的类型）。
pub struct LiveSession {
    pub alive: bool,
    /// 活着、环境读得到、没设配置目录（账号 0）。
    pub bare: bool,
    pub config_dir: Option<String>,
}

/// 此刻有活会话的号（目录，这一族的 `/` 写法）· 有没有认不出号的活会话。
pub(crate) fn busy_of(rows: &[LiveSession]) -> (std::collections::BTreeSet<String>, bool) {
    let live = || rows.iter().filter(|r| r.alive);
    let busy = live()
        .filter_map(|r| r.config_dir.as_deref())
        .map(crate::platform::acct_view::slash_form)
        .collect();
    let unknown = live().any(|r| !r.bare && r.config_dir.is_none());
    (busy, unknown)
}

/// 导入凭据的那个路径：`~/…` 按家目录展开；只收家目录底下的绝对路径（无 `..` 段 · 无控制符）。
fn cred_path(home: &str, raw: &str) -> Result<String, Said> {
    let t = raw.trim();
    let abs = crate::platform::acct_view::slash_form(
        &crate::platform::paths::expand_tilde_text(t, Some(std::path::Path::new(home)))
            .map_err(|s| crate::common::said::Said::new("refused", s))?,
    );
    // 尾部 `/` 先去掉再判：`~/` · `<家>/` 就是家目录本身，不许当成「家目录底下」放过去。
    let abs = abs.trim_end_matches('/');
    let ok = crate::platform::acct_view::is_absolute(abs)
        && !abs.split('/').any(|s| s == "..")
        && !abs.chars().any(char::is_control)
        && is_under(abs, home)
        && abs != home;
    if ok {
        Ok(abs.to_string())
    } else {
        Err(crate::common::said::Said::new(
            "refused",
            copy_text(
                "beAcctWire.cred.outsideHome",
                &[("path", raw), ("home", home)],
            ),
        ))
    }
}

/// 在终端里起 claude 登录 `name` 那一行：`<家>/.cc-monitor/bin/ccm -- --account <名>`（值一律过唯一的 quote）。
fn login_line(home: &str, name: &str) -> String {
    let ccm = join(
        &join(&join(home, crate::common::own_dir::DIR_NAME), "bin"),
        crate::ccm_line::SUBCOMMAND_WORD,
    );
    format!(
        "{} {} {} {}",
        shell_quote_core::posix_quote(&ccm),
        crate::ccm_line::argv::flag::END,
        crate::ccm_line::argv::flag::ACCOUNT,
        shell_quote_core::posix_quote(name)
    )
}

/// 这个号会拿到的那几条别名的名字（三形各一条，`aliases::IN_ORDER`；照它那一家起）。
fn alias_names_for(account: &super::aliases::AliasOwner) -> Vec<String> {
    super::aliases::IN_ORDER
        .into_iter()
        .filter_map(|f| super::aliases::alias_name(account, f))
        .collect()
}

/// 跑一条改动命令。`keys` = 这台 key 表那两口（删号清它那一行、回滚放回去；门递进来）；
/// `live` = 这台此刻的会话（只「修复」那一趟问：有活会话的号不挪实体）。
pub fn run_change(
    d: &dyn Door,
    req: &Request,
    keys: Option<&KeyTable>,
    live: &dyn Fn() -> Vec<LiveSession>,
) -> Result<Done, Said> {
    supported()?;
    let home = home_of(d)?;
    let _held = lock(&home)?;
    let accts = scan::accts_root(&home);
    let (dirs, files, cred) = match req {
        Request::Init(a) => (vec![join(&accts, &a.name)], vec![], None),
        Request::Add(a) => {
            match a.kind {
                AccountKind::ApiKey if a.cred_file.is_some() => {
                    return Err(bad("`credFile` is only for subscription accounts"))
                }
                AccountKind::Subscription if a.key.is_some() || a.base_url.is_some() => {
                    return Err(bad("`key` / `baseUrl` are only for api-key accounts"))
                }
                _ => {}
            }
            let cred = a
                .cred_file
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .map(|raw| cred_path(&home, raw))
                .transpose()?;
            (
                vec![join(&accts, &a.name)],
                cred.iter().cloned().collect(),
                cred,
            )
        }
        _ => (vec![], vec![], None),
    };
    let mut snap = scan::scan(&home, &dirs, &files);
    snap.roots().check().map_err(|e| Said::new("refused", e))?;
    snap.keys = keys.map(|k| KeyRows {
        path: k.path.clone(),
        ids: k.ids.clone(),
    });
    if matches!(req, Request::Repair(_)) {
        (snap.busy, snap.busy_unknown) = busy_of(&live());
    }
    let (plan, dry, extra): (Plan, bool, AccountChange) = match req {
        Request::Rollback(a) => return rollback(d, &snap, a, keys),
        Request::Init(a) => (
            layout::plan_init(&snap, &a.name)?,
            a.dry_run == Some(true),
            AccountChange {
                // 建账号库收的是这台此刻登录的那个身份：缺省那一家的号。
                alias_names: alias_names_for(&super::aliases::AliasOwner {
                    name: a.name.clone(),
                    agent: None,
                }),
                ..AccountChange::default()
            },
        ),
        Request::Add(a) => {
            let want = AddIntent {
                name: a.name.clone(),
                api_key: a.kind == AccountKind::ApiKey,
                cred_file: cred,
                make_default: a.is_default == Some(true),
                agent: a.agent.as_ref().map(|k| k.as_str().to_string()),
            };
            let plan = layout::plan_add(&snap, &want)?;
            let extra = AccountChange {
                account: Some(AccountRef {
                    name: a.name.clone(),
                    config_dir: join(&snap.roots().accts, &a.name),
                }),
                alias_names: alias_names_for(&super::aliases::AliasOwner {
                    name: a.name.clone(),
                    agent: want.agent.clone(),
                }),
                ..AccountChange::default()
            };
            (plan, a.dry_run == Some(true), extra)
        }
        Request::Remove(a) => (
            layout::plan_remove(&snap, &a.name, a.force == Some(true))?,
            a.dry_run == Some(true),
            AccountChange::default(),
        ),
        Request::SetDefault(a) => (
            layout::plan_set_default(&snap, &a.name)?,
            a.dry_run == Some(true),
            AccountChange::default(),
        ),
        Request::Repair(a) => (
            layout::plan_repair(&snap)?,
            a.dry_run == Some(true),
            AccountChange::default(),
        ),
    };
    let r = snap.roots().clone();
    let steps = plan
        .ops
        .iter()
        .map(|op| layout::describe(op, &r.manifest()))
        .collect();
    let mut change = AccountChange {
        notes: plan.notes.clone(),
        ..extra
    };
    if dry {
        change.steps = steps;
        return Ok(Done {
            change,
            alias_events: Vec::new(),
        });
    }
    let zero_email = snap.email_of(&home).unwrap_or_default().to_string();
    let render =
        |m: &super::model::Manifest| m.render(&r.shared, &zero_email, &exec::utc_stamp(true));
    let Applied { backup, steps } =
        exec::apply(d, &r, &plan, snap.manifest_text.as_deref(), &render, keys)?;
    change.applied = !plan.ops.is_empty();
    change.steps = steps;
    change.backup = backup;
    // 写了账号表 ⇒ 比前后（修复 · 设默认 · 隔离不改号的增减 ⇒ 没有事件）。
    let alias_events = match &plan.manifest {
        Some(m) if change.applied => alias_events(&names_of(snap.manifest()), &names_of(Some(m))),
        _ => Vec::new(),
    };
    Ok(Done {
        change,
        alias_events,
    })
}

/// 这台的账号库补号色（一次）：清单里还有号没分到号色 ⇒ 拿账号库那把锁、照库序分好写回（留一份备份，同别的改动）；
/// 都有了 · 没有账号库 · 做不了多账号 ⇒ 不动。只由占着常驻的那一个进程起来时调（与 `rotation.json` 换形写回同一处、同一个写的人）；写不成只出声。
pub fn colors_here(d: &dyn Door) {
    let run = || -> Result<bool, Said> {
        supported()?;
        let home = home_of(d)?;
        let _held = lock(&home)?;
        let snap = scan::scan(&home, &[], &[]);
        if snap.manifest().is_none_or(|m| !m.needs_colors()) {
            return Ok(false);
        }
        snap.roots().check().map_err(|e| Said::new("refused", e))?;
        let plan = layout::plan_colors(&snap)?;
        let r = snap.roots().clone();
        let zero_email = snap.email_of(&home).unwrap_or_default().to_string();
        let render =
            |m: &super::model::Manifest| m.render(&r.shared, &zero_email, &exec::utc_stamp(true));
        exec::apply(d, &r, &plan, snap.manifest_text.as_deref(), &render, None)?;
        Ok(true)
    };
    match run() {
        Ok(true) => tracing::info!("[accounts] 账号库补了号色"),
        Ok(false) => {}
        Err(e) => tracing::warn!(
            "[accounts] 账号库补号色不成：{} {}",
            &cmd_wire::failed::Failed::code_or_fallback(e.code.clone()),
            e.logged()
        ),
    }
}

/// 这台的账号库对齐（[`layout::plan_align`]：按需才建的共用目录接上 · 各号缺的共享链接补上）：拿账号库那把锁、照计划做
/// （留一份备份，同别的改动）；已经接好（空计划）· 没有账号库 · 做不了多账号 ⇒ 不动。
/// 占着常驻的那一个进程起来时 · 经后端起会话之前调（核对 [`run_verify`] 只读、不调它；人要补就点「修复」）；写不成只出声。
pub fn align_here(d: &dyn Door) {
    if supported().is_err() {
        return;
    }
    let run = || -> Result<usize, Said> {
        let home = home_of(d)?;
        let _held = lock(&home)?;
        let snap = scan::scan(&home, &[], &[]);
        if snap.manifest().is_none() {
            return Ok(0);
        }
        snap.roots().check().map_err(|e| Said::new("refused", e))?;
        let plan = layout::plan_align(&snap)?;
        if plan.ops.is_empty() {
            return Ok(0);
        }
        let r = snap.roots().clone();
        let zero_email = snap.email_of(&home).unwrap_or_default().to_string();
        let render =
            |m: &super::model::Manifest| m.render(&r.shared, &zero_email, &exec::utc_stamp(true));
        exec::apply(d, &r, &plan, snap.manifest_text.as_deref(), &render, None)?;
        Ok(plan.ops.len())
    };
    match run() {
        Ok(0) => {}
        Ok(n) => tracing::info!("[accounts] 账号库对齐（{n} 步）"),
        Err(e) => tracing::warn!(
            "[accounts] 账号库对齐不成：{} {}",
            &cmd_wire::failed::Failed::code_or_fallback(e.code.clone()),
            e.logged()
        ),
    }
}

fn rollback(
    d: &dyn Door,
    snap: &Snapshot,
    a: &AccountRollbackArgs,
    keys: Option<&KeyTable>,
) -> Result<Done, Said> {
    // 条件写：编号是这台发的（修复 · 建号 · 删号回包里的那一份），只认它；已还原过的那一份不再动。
    let id = &a.backup;
    if !exec::backup_id_ok(id) {
        return Err(crate::common::said::Said::new(
            "refused",
            copy_text("beAcctWire.rollback.badId", &[("id", id)]),
        ));
    }
    let Some(b) = snap.backups.iter().find(|b| b.id == *id) else {
        return Err(crate::common::said::Said::new(
            "refused",
            copy_text(
                "beAcctWire.rollback.none",
                &[("accts", &snap.roots().accts), ("id", id)],
            ),
        ));
    };
    let Some(undo) = &b.undo else {
        return Err(crate::common::said::Said::new(
            "refused",
            copy_text("beAcctWire.rollback.noUndo", &[("path", &b.path)]),
        ));
    };
    let (steps, bad_lines) = exec::undo_steps(undo);
    let mut change = AccountChange {
        backup: Some(b.id.clone()),
        notes: bad_lines
            .iter()
            .map(|l| copy_text("beAcctWire.rollback.badLine", &[("line", l)]))
            .collect(),
        ..AccountChange::default()
    };
    if b.rolled_back {
        // 重放：上一回已经还原过（回执可能丢在路上），照那一份的步骤原样回、标明这一次没再动。
        change.applied = a.dry_run != Some(true);
        change.steps = steps.iter().map(exec::describe_undo).collect();
        change
            .notes
            .push(copy_text("beAcctWire.rollback.again", &[("id", id)]));
        return Ok(Done {
            change,
            alias_events: Vec::new(),
        });
    }
    if a.dry_run == Some(true) {
        change.steps = steps.iter().map(exec::describe_undo).collect();
        return Ok(Done {
            change,
            alias_events: Vec::new(),
        });
    }
    let (done, failed) = exec::rollback(d, snap.roots(), &b.path, &steps, keys);
    if !failed.is_empty() {
        return Err(crate::common::said::Said::new(
            "io_failed",
            copy_text(
                "beAcctWire.rollback.partial",
                &[
                    ("done", &done.len().to_string()),
                    ("failed", &failed.join("\n")),
                    ("path", &b.path),
                ],
            ),
        ));
    }
    change.applied = true;
    change.steps = done;
    // 回滚把号删了 / 加回了：同一条规则（前后账号表之差）。
    let after = scan::scan(&snap.roots().home, &[], &[]);
    let alias_events = alias_events(&names_of(snap.manifest()), &names_of(after.manifest()));
    Ok(Done {
        change,
        alias_events,
    })
}

/// `accounts-verify`：只读 —— 拍一份快照逐项核，盘上不动；缺的共享链接照实报，补链归「修复」（[`Request::Repair`]）。
pub fn run_verify(d: &dyn Door) -> Result<VerifyReport, Said> {
    supported()?;
    let home = home_of(d)?;
    Ok(super::verify::verify(&scan::scan(&home, &[], &[]), &[]))
}

/// `accounts-login-cmd`：只算那一行（不起进程、不碰盘之外的读）。
pub fn run_login_cmd(d: &dyn Door, a: &AccountNameArgs) -> Result<AccountLoginCmd, Said> {
    supported()?;
    let home = home_of(d)?;
    let snap = scan::scan(&home, &[], &[]);
    let known = snap.manifest().is_some_and(|m| m.find(&a.name).is_some());
    if !known {
        return Err(crate::common::said::Said::new(
            "refused",
            copy_text("beAcctPlan.account.unknown", &[("name", &a.name)]),
        ));
    }
    Ok(AccountLoginCmd {
        cmd: login_line(&home, &a.name),
    })
}

#[cfg(test)]
#[path = "../../../../tests/backend/accounts/manage/wire_tests.rs"]
mod tests;
