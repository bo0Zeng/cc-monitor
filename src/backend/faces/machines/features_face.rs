//! 帧面 `features-matrix`：各台 × 各插件的成品。一列就是那台自己报的那份 `FeatureState`（本机照进程入口接上的，别台照那台连着的
//! 那条连接的 hello `features`），不拿本机的清单替别台算、也不替它补格；每格那一句在这里写好，界面只摆。

use crate::common::said::Said;
use crate::wire::spec::{users, FeatureOn, FeatureState, Tier};
use cmd_wire::machines::features::{FeatureCell, FeatureColumn, FeaturesMatrixReply};
use copy_core::copy_text;

/// 一台报的那一列：名字 · 报的那几格（`None` ＝ 那台 hello 里没有 `features`）· 这一列说不清的那一句。
pub struct Reported {
    pub machine: String,
    pub states: Option<Vec<FeatureState>>,
    pub said: Option<String>,
}

/// 一格那一句：头一个成立的（缺东西 · 关着 · 内核 · 有人用 · 开着）。
fn cell_said(machine: &str, s: &FeatureState, users: &[String]) -> String {
    match (&s.state, s.tier) {
        (FeatureOn::Gap { code }, _) => copy_core::unavailable(code, machine),
        (FeatureOn::Off, _) => copy_text("beFeatures.cell.off", &[]),
        (FeatureOn::On, Tier::Core) => copy_text("beFeatures.cell.core", &[]),
        (FeatureOn::On, Tier::Optional) if !users.is_empty() => copy_text(
            "beFeatures.cell.users",
            &[("users", &users.join(&copy_text("kit.text.sep", &[])))],
        ),
        (FeatureOn::On, Tier::Optional) => copy_text("beFeatures.cell.on", &[]),
    }
}

fn column(r: Reported) -> FeatureColumn {
    let Some(states) = r.states else {
        return FeatureColumn {
            machine: r.machine,
            said: Some(copy_text("beFeatures.column.silent", &[])),
            cells: vec![],
        };
    };
    let cells = states
        .iter()
        .map(|s| FeatureCell {
            name: s.name.clone(),
            tier: s.tier,
            state: s.state.clone(),
            next: s.next.unwrap_or(s.state != FeatureOn::Off),
            title: s.title.clone().unwrap_or_else(|| s.name.clone()),
            said: cell_said(&r.machine, s, &users(&states, &s.name)),
        })
        .collect();
    FeatureColumn {
        machine: r.machine,
        said: r.said,
        cells,
    }
}

/// 拼矩阵：本机在前，别台按名字。
pub fn matrix(local: Reported, mut others: Vec<Reported>) -> FeaturesMatrixReply {
    others.sort_by(|a, b| a.machine.cmp(&b.machine));
    FeaturesMatrixReply {
        columns: std::iter::once(local).chain(others).map(column).collect(),
    }
}

/// 本机那一列：照进程入口接上的（没接上 ⇒ 那一份失败）。
fn local() -> Result<Reported, Said> {
    let hook = crate::control::machines::features::hooked()?;
    Ok(Reported {
        machine: copy_core::local_machine(),
        states: Some((hook.states)()),
        said: (hook.unreadable)().map(|_| copy_text("beFeatures.file.unreadable", &[])),
    })
}

/// 别台那几列：此刻连着的各台那一条连接的 hello。
fn attached() -> Vec<Reported> {
    crate::control::feeds::hellos_now()
        .into_iter()
        .map(|(machine, line)| reported_from_hello(machine, &line))
        .collect()
}

/// hello 里只取 `features` 那一格（别的格的形状变了不连累它）。
#[derive(serde::Deserialize)]
struct FeaturesOnly {
    #[serde(default)]
    features: Vec<FeatureState>,
}

/// 一台连着的那条连接的 hello ⇒ 它那一列：没带 `features` ⇒ 没有格（那一句由 [`column`] 写）；带了却解不开 ⇒ 没有格、说读不懂。
pub fn reported_from_hello(machine: String, line: &str) -> Reported {
    match serde_json::from_str::<FeaturesOnly>(line) {
        Ok(h) if h.features.is_empty() => Reported {
            machine,
            states: None,
            said: None,
        },
        Ok(h) => Reported {
            machine,
            states: Some(h.features),
            said: None,
        },
        Err(_) => Reported {
            machine,
            states: Some(Vec::new()),
            said: Some(copy_text("beFeatures.column.garbled", &[])),
        },
    }
}

crate::wire::typed::codes! {
    /// `features-matrix` 的码：清单没接上。
    pub enum FeaturesMatrixErr {
        Refused = "refused",
    }
}

/// `features-matrix`：各台 × 各插件（读内存里的 ⇒ 阻塞档也一瞬）。
pub struct FeaturesMatrixCmd;

impl crate::wire::typed::Command for FeaturesMatrixCmd {
    const NAME: &'static str = "features-matrix";
    const TAKES_INPUT: bool = false;
    type Req = crate::wire::typed::NoArgs;
    type Reply = FeaturesMatrixReply;
    type Err = FeaturesMatrixErr;
}

impl crate::wire::typed::Handle for FeaturesMatrixCmd {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        _req: crate::wire::typed::NoArgs,
        _cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<FeaturesMatrixReply, FeaturesMatrixErr> {
        Ok(matrix(
            local().map_err(FeaturesMatrixErr::Refused)?,
            attached(),
        ))
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/faces/machines/features_face_tests.rs"]
mod tests;
