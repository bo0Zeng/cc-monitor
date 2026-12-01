//! **这台关了哪几个插件**：`~/.cc-monitor/features.json`（[`relay_route_core::FEATURES_FILE`]，机器配置），只记关了的（没有这份 ⇒ 全开）。
//! 读一次的是登记处（进程起来后头一次用到时，`stream/inbound/registry`）；本模块是那份文件的形状 · 读 · 写与 `features-set`。
//! 关不关得掉的判定只在 `wire::spec::refuse_off`，照运行时全集（编进来的 ＋ 插件名单投的）判；那一份由进程入口经 [`on_features`] 接上（本包够不着登记处）。

use crate::common::said::Said;
use crate::wire::spec::{refuse_off, Feature, FeatureState, Refusal};
use cmd_wire::machines::features::{FeaturesSet, FeaturesSetReply};
use copy_core::copy_text;
use std::path::{Path, PathBuf};

/// 那份文件的声明（状态：读不懂不覆盖、照实说）。
pub(crate) const DOC: crate::common::own_state::Doc<Off> =
    crate::common::own_state::Doc::of(&relay_route_core::FEATURES_FILE);

/// 盘上那一形：关了哪几个。
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Off {
    pub off: Vec<String>,
}

/// 某个家目录底下那份文件。
pub fn path_in(home: &Path) -> PathBuf {
    home.join(DOC.rel)
}

/// 读一次那份文件：没有 · `{off}` · 读不懂（带那一句）。
pub fn read_off(home: &Path) -> crate::common::own_state::Read<Off> {
    DOC.read(&path_in(home))
}

/// 进程入口交来的那一份：编进来的清单 · 取运行时全集的那一手 · 本机那一份 `FeatureState` 的取法 · 起来时读不懂的那一句。
#[derive(Clone, Copy)]
pub struct FeatureHook {
    /// 编进来的（`plugins-add` 判名字撞没撞：不为它起名单里的插件）。
    pub built_in: &'static [Feature],
    /// 运行时全集（`features-set` 判关不关得掉；头一次取时照插件名单拼）。
    pub all: fn() -> &'static [Feature],
    pub states: fn() -> Vec<FeatureState>,
    pub unreadable: fn() -> Option<Said>,
}

static HOOK: std::sync::OnceLock<FeatureHook> = std::sync::OnceLock::new();

/// 进程入口接上那一份；接过一次 ⇒ `Err`（第一次那一份留着）。
pub fn on_features(h: FeatureHook) -> Result<(), FeatureHook> {
    HOOK.set(h)
}

/// 接上的那一份；没接上 ⇒ `refused` · 那一句。
pub fn hooked() -> Result<FeatureHook, Said> {
    HOOK.get().copied().ok_or_else(unhooked)
}

/// 没接上时的那一份失败（`features-set` · `features-matrix` 同用）。
pub fn unhooked() -> Said {
    crate::common::said::Said::new("refused", copy_text("beFeatures.hook.missing", &[]))
}

crate::wire::typed::codes! {
    /// `features-set` 的码：关不掉（内核 · 被用着 · 认不得）· 写没成。
    pub enum FeaturesSetErr {
        Refused = "refused",
        IoFailed = "io_failed",
    }
}

/// 关不掉的那一句。
pub fn refusal_said(r: &Refusal) -> String {
    match r {
        Refusal::Unknown { name } => copy_text("beFeatures.refuse.unknown", &[("name", name)]),
        Refusal::Core { name } => copy_text("beFeatures.refuse.core", &[("name", name)]),
        Refusal::Needed { name, by } => copy_text(
            "beFeatures.refuse.needed",
            &[
                ("name", name),
                ("users", &by.join(&copy_text("kit.text.sep", &[]))),
            ],
        ),
    }
}

/// `features-set` 的本体（清单 · 写口是参数；写到写口的家里）：判 → 整份写。拒 ⇒ 一个字节不写。
pub fn answer_set_in(
    all: &[Feature],
    own: &crate::platform::Own,
    req: &FeaturesSet,
) -> Result<FeaturesSetReply, FeaturesSetErr> {
    if let Some(r) = refuse_off(all, &req.off) {
        return Err(FeaturesSetErr::Refused(refusal_said(&r).into()));
    }
    write(
        own,
        &Off {
            off: req.off.clone(),
        },
    )
    .map_err(FeaturesSetErr::IoFailed)?;
    Ok(FeaturesSetReply {
        said: copy_text("beFeatures.set.restart", &[]),
    })
}

/// 整份写（`own_state` 那一口；cc-monitor 自己家里的机器配置）。
fn write(own: &crate::platform::Own, v: &Off) -> Result<(), Said> {
    let dir = own.home_dir()?;
    own.ensure_dir(&dir).map_err(|e| {
        Said::with_raw(
            copy_text(
                "reason.fs.writeFailed",
                &[
                    ("path", &dir.as_path().display().to_string()),
                    ("why", &copy_core::io_reason(e.kind())),
                ],
            ),
            &e,
        )
    })?;
    let held = own.lock(&dir)?;
    DOC.write(own, &dir, &held, v)
}

/// `features-set`：改这台关了哪几个，重启才生效（写自家状态 ⇒ 只递写句柄）。
pub struct FeaturesSetCmd;

impl crate::wire::typed::Command for FeaturesSetCmd {
    const NAME: &'static str = "features-set";
    type Req = FeaturesSet;
    type Reply = FeaturesSetReply;
    type Err = FeaturesSetErr;
}

impl crate::wire::typed::Handle for FeaturesSetCmd {
    type Needs = crate::wire::typed::needs::Own;
    fn run(
        req: FeaturesSet,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<FeaturesSetReply, FeaturesSetErr>> + Send + 'static
    {
        let (_cx, own) = cx.split();
        async move {
            let hook = hooked().map_err(FeaturesSetErr::Refused)?;
            answer_set_in((hook.all)(), &own, &req)
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/control/machines/features_tests.rs"]
mod tests;
