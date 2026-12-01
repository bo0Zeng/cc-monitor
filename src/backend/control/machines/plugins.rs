//! **这台的插件名单**：`~/.cc-monitor/plugins.json`（[`relay_route_core::PLUGINS_FILE`]，机器配置），独立进程的插件一行一个（名字 · 程序的绝对路径）。
//! 唯一写口是 `plugins-add {path}` · `plugins-remove {name}`（界面与 `ccm` 子命令同一处）。名单只管有没有，开不开照 `features.json`。
//! `plugins-add` 起一次那个程序要它的插件清单，名字照清单记；问的那一手住登记处的插件流，由进程入口经 [`on_ask`] 接上（本包不引登记处）。
//! 不扫 PATH、不自动发现；程序挪走了那一行照留（那个插件 `gap`，由 `plugins-remove` 删）。

use crate::common::said::Said;
use crate::wire::spec::Feature;
use cmd_wire::plugin::list::{PluginList, PluginRow, PluginsAddReq, PluginsRemoveReq};
use cmd_wire::plugin::manifest::Manifest;
use copy_core::copy_text;
use std::path::Path;

/// 那份文件的声明（状态：读不懂不覆盖、照实说）。
pub(crate) const DOC: crate::common::own_state::Doc<PluginList> =
    crate::common::own_state::Doc::of(&relay_route_core::PLUGINS_FILE);

/// 读一次那份文件（`home` 是家目录）：没有 · 名单 · 读不懂（带那一句）。
pub fn read_list(home: &Path) -> crate::common::own_state::Read<PluginList> {
    DOC.read(&home.join(DOC.rel))
}

/// 问一个程序要它的插件清单：问不成 ⇒ 给人看的那一句（带系统原话，`plugins-add` 拒时照带）。
pub type Ask = fn(&Path) -> Result<Manifest, Said>;

static ASK: std::sync::OnceLock<Ask> = std::sync::OnceLock::new();

/// 进程入口接上问的那一手；接过一次 ⇒ `Err`（第一次那一份留着）。
pub fn on_ask(f: Ask) -> Result<(), Ask> {
    ASK.set(f)
}

crate::wire::typed::codes! {
    /// `plugins-add` · `plugins-remove` 的码：拒（路径不对 · 撞了 · 问不成 · 没有这一行 · 那份读不懂）· 写没成。
    pub enum PluginsErr {
        Refused = "refused",
        IoFailed = "io_failed",
    }
}

fn refused(said: String) -> PluginsErr {
    PluginsErr::Refused(said.into())
}

/// 锁着家目录读改写一次：`edit` 拿此刻的名单交改完的（或拒）；拒 ⇒ 一个字节不写。
fn rewrite(
    own: &crate::platform::Own,
    edit: impl FnOnce(PluginList) -> Result<PluginList, PluginsErr>,
) -> Result<PluginList, PluginsErr> {
    use crate::common::own_state::Read;
    let dir = own.home_dir().map_err(PluginsErr::IoFailed)?;
    own.ensure_dir(&dir).map_err(|e| {
        PluginsErr::IoFailed(Said::with_raw(
            copy_text(
                "reason.fs.writeFailed",
                &[
                    ("path", &dir.as_path().display().to_string()),
                    ("why", &copy_core::io_reason(e.kind())),
                ],
            ),
            &e,
        ))
    })?;
    let held = own.lock(&dir).map_err(PluginsErr::IoFailed)?;
    let now = match DOC.read(&dir.as_path().join(relay_route_core::file_name_of(DOC.rel))) {
        Read::Present(l) => l,
        Read::Absent => PluginList::default(),
        Read::Unreadable(s) => return Err(PluginsErr::Refused(s)),
    };
    let next = edit(now)?;
    DOC.write(own, &dir, &held, &next)
        .map_err(PluginsErr::IoFailed)?;
    Ok(next)
}

/// `plugins-add` 的本体（编进来的清单 · 问的那一手是参数）：绝对路径 · 不在名单里 · 问得到清单 · 名字不撞 ⇒ 加在末尾、回整份。
/// 问清单在锁外（起程序最多等那一问的期限）；路径 · 名字在锁里再判一次。
pub fn add_in(
    own: &crate::platform::Own,
    built_in: &[Feature],
    ask: Ask,
    req: &PluginsAddReq,
) -> Result<PluginList, PluginsErr> {
    let path = Path::new(&req.path);
    if !path.is_absolute() {
        return Err(refused(copy_text(
            "bePlugins.add.relative",
            &[("path", &req.path)],
        )));
    }
    let taken = || refused(copy_text("bePlugins.add.pathTaken", &[("path", &req.path)]));
    // 先不加锁看一眼：已在名单里 · 那份读不懂 ⇒ 不起那个程序（锁里照样会拒）。
    let home = own.home_dir().map_err(PluginsErr::IoFailed)?;
    match DOC.read(&home.as_path().join(relay_route_core::file_name_of(DOC.rel))) {
        crate::common::own_state::Read::Present(l)
            if l.plugins.iter().any(|r| r.path == req.path) =>
        {
            return Err(taken())
        }
        crate::common::own_state::Read::Unreadable(s) => return Err(PluginsErr::Refused(s)),
        _ => {}
    }
    // 起那个程序问清单（最多问一次的期限）时不攥家目录锁：别处的写不被它挡住。
    let name = ask(path).map_err(PluginsErr::Refused)?.name;
    // 锁上再判一次：问的那几秒里别处写了照拒。
    rewrite(own, |mut list| {
        if list.plugins.iter().any(|r| r.path == req.path) {
            return Err(taken());
        }
        if built_in.iter().any(|f| f.name == name) || list.plugins.iter().any(|r| r.name == name) {
            return Err(refused(copy_text(
                "bePlugins.add.nameTaken",
                &[("name", &name)],
            )));
        }
        list.plugins.push(PluginRow {
            name,
            path: req.path.clone(),
        });
        Ok(list)
    })
}

/// `plugins-remove` 的本体：名单里有那一行 ⇒ 删掉、回整份；没有 ⇒ 拒。
pub fn remove_in(
    own: &crate::platform::Own,
    req: &PluginsRemoveReq,
) -> Result<PluginList, PluginsErr> {
    rewrite(own, |mut list| {
        let before = list.plugins.len();
        list.plugins.retain(|r| r.name != req.name);
        if list.plugins.len() == before {
            return Err(refused(copy_text(
                "bePlugins.remove.unknown",
                &[("name", &req.name)],
            )));
        }
        Ok(list)
    })
}

/// `plugins-add`：加一个独立进程的插件（写自家状态 ⇒ 只递写句柄）。
pub struct PluginsAddCmd;

impl crate::wire::typed::Command for PluginsAddCmd {
    crate::wire::typed::by_call!(PluginsAddReq);
    type Err = PluginsErr;
}

impl crate::wire::typed::Handle for PluginsAddCmd {
    type Needs = crate::wire::typed::needs::Own;
    fn run(
        req: PluginsAddReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<PluginList, PluginsErr>> + Send + 'static {
        let (_cx, own) = cx.split();
        async move {
            let ask = ASK
                .get()
                .copied()
                .ok_or_else(|| refused(copy_text("bePlugins.hook.missing", &[])))?;
            let built_in = crate::control::machines::features::hooked()
                .map_err(PluginsErr::Refused)?
                .built_in;
            add_in(&own, built_in, ask, &req)
        }
    }
}

/// `plugins-remove`：从名单里删一行。
pub struct PluginsRemoveCmd;

impl crate::wire::typed::Command for PluginsRemoveCmd {
    crate::wire::typed::by_call!(PluginsRemoveReq);
    type Err = PluginsErr;
}

impl crate::wire::typed::Handle for PluginsRemoveCmd {
    type Needs = crate::wire::typed::needs::Own;
    fn run(
        req: PluginsRemoveReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<PluginList, PluginsErr>> + Send + 'static {
        let (_cx, own) = cx.split();
        async move { remove_in(&own, &req) }
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/control/machines/plugins_tests.rs"]
mod tests;
