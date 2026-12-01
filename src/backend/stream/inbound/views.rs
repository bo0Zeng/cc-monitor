//! 请求信封里的 `view`（出口的声明）：登记处统一解、统一拒、统一投影。帧面与 CLI 面同一处。
//!
//! 每条命令的应答里**哪几处住着哪件成品**写在它的登记行上（`CommandSpec::places`）；
//! 声明点了这条命令不出的成品 ⇒ `bad_args`（不静默当没说）。没登记的命令带 `view` 一样拒。
//! 挑格去格的本体在 `faces/project.rs`（只那一处）。

use crate::common::said::Said;
use crate::faces::project::{project_reply, Known, View};
use crate::wire::spec::Product;
use crate::wire::Request;
use serde_json::Value;

/// 这几个插件登的成品，照清单先后接起来。
pub(crate) fn products_in(
    list: &[crate::wire::spec::Feature],
) -> impl Iterator<Item = &'static Product> + Clone + '_ {
    list.iter().flat_map(|f| f.products)
}

/// 声明认得的成品与格：这台开着的插件登的成品（[`products_in`]）走一遍格目录（进程里头一次问时算一次）。
/// 关了的插件，它的成品点了与没这件成品一样回 `bad_args`。
pub(crate) fn known() -> &'static Known {
    static K: std::sync::OnceLock<Known> = std::sync::OnceLock::new();
    K.get_or_init(|| Known::of(products_in(super::registry::on())))
}

/// 照登记处认得的成品与格解一份声明（[`crate::faces::project::parse_view`]）。
pub(crate) fn parse_view(v: &Value) -> Result<Option<View>, String> {
    crate::faces::project::parse_view(v, known())
}

/// 这条命令的应答里成品住的那几处：它登记行上的 `places`（不认得的命令 ⇒ 空）。
fn places_of(cmd: &str) -> &'static [(&'static str, &'static str)] {
    super::lookup(cmd).map_or(&[], |s| s.places)
}

/// 一条请求的投影：校验过的声明 ＋ 这条命令的那几处。没带声明 ⇒ 原样。
#[derive(Debug, Clone, Default)]
pub(crate) struct Plan {
    view: Option<(View, &'static [(&'static str, &'static str)])>,
}

impl Plan {
    /// 成功的应答照声明裁好。
    pub(crate) fn apply(&self, data: Option<Value>) -> Option<Value> {
        match (&self.view, data) {
            (Some((view, places)), Some(mut v)) => {
                project_reply(&mut v, places, view);
                Some(v)
            }
            (_, d) => d,
        }
    }
}

/// 解这条请求的 `view`：认不出的词 · 成品 · 格，或点了这条命令不出的成品 ⇒ `bad_args`（那几处进复制详情）。
pub(crate) fn plan_of(req: &Request) -> Result<Plan, Said> {
    plan_for(&req.cmd, &req.view)
}

/// [`plan_of`] 的本体（命令名与声明分开给：CLI 面在建请求之前就要拒）。
pub(crate) fn plan_for(cmd: &str, view: &Value) -> Result<Plan, Said> {
    let refuse = |detail: String| {
        crate::common::said::Said::new(
            "bad_args",
            crate::common::contract::malformed_said(&format!("{cmd}: {detail}")),
        )
    };
    let Some(view) = parse_view(view).map_err(refuse)? else {
        return Ok(Plan::default());
    };
    let places = places_of(cmd);
    let stray: Vec<&str> = view
        .products()
        .into_iter()
        .filter(|p| !places.iter().any(|(_, q)| q == p))
        .collect();
    // 这条命令不出成品 ⇒ 点了成品的、具名预设（不点名成品）都拒（不当没说）；空声明 ＝ 全量，照收。
    if places.is_empty() && (!stray.is_empty() || view.is_preset()) {
        return Err(refuse(if stray.is_empty() {
            format!("`{cmd}` takes no view")
        } else {
            format!("`{cmd}` takes no view (view names {})", stray.join(", "))
        }));
    }
    if !stray.is_empty() {
        return Err(refuse(format!(
            "view names {} but `{cmd}` carries {}",
            stray.join(", "),
            places
                .iter()
                .map(|(_, q)| *q)
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }
    Ok(Plan {
        view: Some((view, places)),
    })
}

/// 推送帧 kind → 帧里成品住的那几处（同登记行上 `places` 的写法；空串 ＝ 整帧就是那件成品）。这条流的声明只许点这几件。
pub(crate) const STREAM_PLACES: &[(&str, &[(&str, &str)])] = &[
    ("line", &[("record", "record")]),
    ("session_added", &[("", "session_added")]),
    ("session_status", &[("", "session_status")]),
    ("session_left", &[("", "session_left")]),
];

/// **一条流的出口声明**（流模式起参 `--view`）：与请求信封的 `view` 同一套词、同一处解（[`parse_view`]）、
/// 同一处裁（[`project_reply`]）；只许点推送帧里住着的那几件成品（[`STREAM_PLACES`]）。应答不受它管（应答各按各的请求信封）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamView(View);

impl StreamView {
    /// 解、校验。缺 / `null` ⇒ `Ok(None)`（全量）；认不出 · 点了流上不出的成品 ⇒ `Err(那几处)`。
    pub fn parse(v: &Value) -> Result<Option<StreamView>, String> {
        let Some(view) = parse_view(v)? else {
            return Ok(None);
        };
        let stray: Vec<&str> = view
            .products()
            .into_iter()
            .filter(|p| {
                !STREAM_PLACES
                    .iter()
                    .any(|(_, places)| places.iter().any(|(_, q)| q == p))
            })
            .collect();
        if !stray.is_empty() {
            return Err(format!(
                "view names {} but the stream carries record, session_added, session_status, session_left",
                stray.join(", ")
            ));
        }
        Ok(Some(StreamView(view)))
    }

    /// 这一帧（已序列化成一团）照声明裁好。帧的 `kind` 不受裁（挑格只挑成品的格，不挑帧的标签）。
    pub fn apply(&self, frame: &mut Value) {
        let Some(kind) = frame
            .get("kind")
            .and_then(Value::as_str)
            .map(str::to_string)
        else {
            return;
        };
        let Some((_, places)) = STREAM_PLACES.iter().find(|(k, _)| *k == kind) else {
            return;
        };
        // 点名了那件成品，或具名预设的挑法表里有它（预设不点名成品）。
        if !places.iter().any(|(_, q)| self.0.touches(q)) {
            return;
        }
        project_reply(frame, places, &self.0);
        if let Some(o) = frame.as_object_mut() {
            o.insert("kind".to_string(), Value::String(kind));
        }
    }
}

/// [`crate::wire::to_line`] 照这条流的出口声明裁过（[`StreamView`]；`None` ＝ 全量，字节与 `to_line` 同）。流的写者对每一帧调它。
pub fn to_line_viewed(
    frame: &crate::wire::WireFrame,
    view: Option<&StreamView>,
) -> serde_json::Result<String> {
    let Some(view) = view else {
        return crate::wire::to_line(frame);
    };
    let mut v = serde_json::to_value(frame)?;
    view.apply(&mut v);
    let mut s = serde_json::to_string(&v)?;
    s.push('\n');
    Ok(s)
}

#[cfg(test)]
#[path = "../../../../tests/backend/stream/views_tests.rs"]
mod tests;

/// 一条流的客户端要了什么：时区 ＋ 出口的声明。缺 ＝ 全量（bg 会话照宣告、`session_added` 带 `pid`；历史一律不重放，客户端按骨架 / 尾段补）。
/// 只从 argv 造（`stream::cli::split_stream_flags`）。
#[derive(Debug, Clone, PartialEq)]
pub struct StreamWants {
    /// [`crate::wire::cli_words::TZ_FLAG`] `<IANA 名>`：看的那一台的时区 —— 这条流推出去的「几点」（`line.record.timeText` 一类）按它写；
    /// 一次性 CLI 面的回包同样按它写。没写 ⇒ 这一台（[`crate::common::time::Tz::here`]）；写了却缺值 · 认不得 ⇒ UTC。
    pub tz: crate::common::time::Tz,
    /// 这条流的出口声明（attach 行的 `view` · 流模式起参的 [`crate::wire::cli_words::VIEW_FLAG`]，与请求信封的 `view` 同一套词）：推出去的帧照它裁格
    /// （[`StreamView`]）。缺 ＝ 全量。
    pub view: Option<StreamView>,
}

/// 什么都没写：看的人就在这一台、全量。
impl Default for StreamWants {
    fn default() -> Self {
        Self {
            tz: crate::common::time::Tz::here(),
            view: None,
        }
    }
}
