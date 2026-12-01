//! 插件流：独立进程那一种绑定怎么问一次（帧的形状住 `cmd_wire::plugin::frame`）。
//!
//! 先后：起那个程序（只经外部程序口 `plugin::invoke`），标准输入写 `hello` 与要发的那一帧（只问插件清单时不带）再关上；
//! 标准输出头一行是插件清单、接口版本要在 [`INTERFACES`] 里，余下每行一帧。命是 `on_demand`：问一次起一次、答完就退，不重试。
//! 坏法交给登记处（[`Broke`]：路径不在 · 在却起不来 · 退非零 · 过期限 · 契约 · 接口版本；翻成 `gap` 的码在绑定那一层）。

use cmd_wire::plugin::frame::{FromPlugin, Hello, ToPlugin};
use cmd_wire::plugin::manifest::Manifest;
use copy_core::copy_text;
use copy_core::said::Said;
use std::path::Path;

/// ccm 认的插件接口版本：`hello` 里发这一组，插件清单回它用的那一个。
pub(super) const INTERFACES: &[u32] = &[1];

/// 问一次没成的那几种。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Broke {
    /// 名单里那条路径不在。
    NotFound,
    /// 在、却起不来（没权限 · 不是可执行格式 …）：外部程序口写好的那一句（带原因词）与系统原话。
    NotRun(Said),
    /// 退非零（`None` ＝ 被信号打断）。
    Exited(Option<i32>),
    /// 过了期限，整组被收掉。
    TimedOut,
    /// 回的东西对不上契约：头一行不是插件清单 · 某一行读不开（那一句带着）。
    Contract(String),
    /// 插件清单的接口版本不在 [`INTERFACES`] 里。
    Interface(u32),
}

/// 问成了：插件清单与它之后回的每一帧（照回的先后）。
#[derive(Debug)]
pub(super) struct Answer {
    pub(super) manifest: Manifest,
    pub(super) frames: Vec<FromPlugin>,
}

/// 喂进标准输入的那几行：`hello`，再跟要发的那一帧。
pub(super) fn fed(then: Option<&ToPlugin>) -> String {
    let hello = ToPlugin::Hello(Hello {
        interfaces: INTERFACES.to_vec(),
    });
    let mut s = hello.line();
    if let Some(f) = then {
        s.push_str(&f.line());
    }
    s
}

/// 问一次：起 `bin`、喂 [`fed`]、等它在 `within_ms` 之内答完（期限向上取整到秒，归起子进程原语）。
pub(super) fn ask(bin: &Path, then: Option<&ToPlugin>, within_ms: u64) -> Result<Answer, Broke> {
    if !bin.is_file() {
        return Err(Broke::NotFound);
    }
    let input = fed(then);
    let done = crate::plugin::invoke::run_fed(
        bin,
        &[],
        within_ms.div_ceil(1000).max(1),
        &[],
        None,
        Some(input.as_bytes()),
    )
    .map_err(|e| Broke::NotRun(not_run_said(bin, e)))?;
    if done.waited_secs.is_some() {
        return Err(Broke::TimedOut);
    }
    if done.code != Some(0) {
        return Err(Broke::Exited(done.code));
    }
    read(&String::from_utf8_lossy(&done.stdout))
}

/// 读回它交的标准输出：头一行插件清单，余下每行一帧。
pub(super) fn read(out: &str) -> Result<Answer, Broke> {
    let mut lines = out.lines().filter(|l| !l.trim().is_empty());
    let manifest = match lines.next().map(FromPlugin::decode) {
        Some(Ok(FromPlugin::Manifest(m))) => m,
        Some(Ok(_)) | None => {
            return Err(Broke::Contract(copy_text("bePlugins.link.noManifest", &[])))
        }
        Some(Err(e)) => return Err(Broke::Contract(e)),
    };
    if !INTERFACES.contains(&manifest.interface) {
        return Err(Broke::Interface(manifest.interface));
    }
    let frames = lines
        .map(FromPlugin::decode)
        .collect::<Result<Vec<_>, _>>()
        .map_err(Broke::Contract)?;
    Ok(Answer { manifest, frames })
}

/// 起不来那一刻外部程序口交的 → 那一句（带原因词）＋ 系统原话。参数塞不进一次调用那一形没有原话（本层不带 argv，碰不上）。
fn not_run_said(bin: &Path, e: crate::plugin::invoke::NotRun) -> Said {
    match e {
        crate::plugin::invoke::NotRun::Failed(s) => s,
        crate::plugin::invoke::NotRun::ArgListTooLong => Said::from(copy_text(
            "beInvoke.notRun.failed",
            &[
                ("bin", &bin.display().to_string()),
                (
                    "why",
                    &copy_core::io_reason(std::io::ErrorKind::ArgumentListTooLong),
                ),
            ],
        )),
    }
}

impl Broke {
    /// 给人看的那一句（[`Self::said_of`] 连原话交出去时取的就是它）。
    pub(super) fn said(&self, bin: &Path) -> String {
        let path = bin.display().to_string();
        match self {
            Broke::NotFound => copy_text("bePlugins.link.notFound", &[("path", &path)]),
            Broke::NotRun(s) => s.said.clone(),
            Broke::Exited(Some(c)) => copy_text(
                "bePlugins.link.exited",
                &[("path", &path), ("rc", &c.to_string())],
            ),
            Broke::Exited(None) => copy_text("bePlugins.link.killed", &[("path", &path)]),
            Broke::TimedOut => copy_text("bePlugins.link.timedOut", &[("path", &path)]),
            Broke::Contract(why) => {
                copy_text("bePlugins.link.contract", &[("path", &path), ("why", why)])
            }
            Broke::Interface(v) => copy_text(
                "bePlugins.link.interface",
                &[("path", &path), ("version", &v.to_string())],
            ),
        }
    }

    /// 同 [`Self::said`]，连下层原话（起不来那一形的系统原话）：`gap` 的失败信封与问插件清单（[`manifest_of`]，`plugins-add` 拒时照带）用它。
    pub(super) fn said_of(&self, bin: &Path) -> Said {
        match self {
            Broke::NotRun(s) => s.clone(),
            other => Said::from(other.said(bin)),
        }
    }
}

/// 问那个程序要它的插件清单（`plugins-add` 经进程入口接上的那一手）：问不成 ⇒ 那一句连系统原话（`plugins-add` 拒时照带）。
pub(crate) fn manifest_of(bin: &Path) -> Result<Manifest, Said> {
    ask(bin, None, ASK_MS)
        .map(|a| a.manifest)
        .map_err(|b| b.said_of(bin))
}

/// 只要插件清单的那一问给多久。
pub(super) const ASK_MS: u64 = 10_000;

#[cfg(test)]
#[path = "../../../../../tests/backend/plugin/link_tests.rs"]
mod tests;
