//! Claude 回包头 → 通用的额度快照（[`crate::agents::QuotaReading`]）。这一族头名只住这里。
//!
//! 读法照 claude 程序自己的读法：
//!
//! | 头（前缀之后） | 值 | 读成 |
//! |---|---|---|
//! | `status` | `allowed` · `allowed_warning` · `rejected` | `status`；缺这个头 ⇒ 限流器没跑，整族不读 |
//! | `reset` | unix 秒（数字串，可带小数，取整） | `resets_at`（卡着的那个窗口） |
//! | `representative-claim` | `five_hour` · `seven_day` · … | `limiting` |
//! | `<窗口>-utilization` · `<窗口>-reset` · `<窗口>-surpassed-threshold` | 小数 · unix 秒 · 小数 | 一个 [`QuotaWindow`]；窗口见 [`WINDOWS`] |
//! | `overage-status` · `overage-reset` · `overage-disabled-reason` · `overage-in-use` | 三值 · unix 秒 · 原值 · `true` | `overage` |
//!
//! | `<窗口>-status`（`overage` 段除外） | 三值 | 不另记：限流器说 `rejected` 时，说 `rejected` 的那几窗拉长 `resets_at`（见下） |
//!
//! 被拒与否不在这里判（通用层 [`crate::agents::judged`] 一处判）。这里只把读数写准：限流器说 `rejected` 时，
//! `resets_at` ＝ `reset` 与说 `rejected` 的那几窗各自的重置里晚的那个（某一窗单独被拒、用量没到 100 也一样）。
//! 限流器没说话的 429（短时限流；API key 号的回包永远没有这一族）⇒ 什么都不读：不记被拒、不换号、不停发，
//! 上游那一发原样交下去（claude 自己退避）。

use crate::agents::{
    header, retry_at, LimitReply, Outcome, QuotaOverage, QuotaReading, QuotaStatus, QuotaWindow,
    Reply, Unusable, TOO_MANY_REQUESTS,
};
use cmd_wire::accounts::quota::{SLOT_5H, SLOT_7D};

const PREFIX: &str = "anthropic-ratelimit-unified-";

/// 有分窗口读数的那几个窗口：（读成的窗口名, 头里的那一段）。
pub(crate) const WINDOWS: &[(&str, &str)] = &[
    ("five_hour", "5h"),
    ("seven_day", "7d"),
    ("seven_day_overage_included", "7d_oi"),
    ("overage", "overage"),
];

/// 窗口名 → 语义位：5 小时那一个是 `5h`；7 天那几个（含分模型的）是 `7d`；超额那一档没有语义位。
pub fn slot_of(name: &str) -> Option<&'static str> {
    match name {
        "five_hour" => Some(SLOT_5H),
        n if n.starts_with("seven_day") => Some(SLOT_7D),
        _ => None,
    }
}

/// 按模型（或别的分档）的 7 天窗口名的前缀：`seven_day_<档>`。
const SEVEN_DAY_OF: &str = "seven_day_";

/// 窗口名 → 窗口键（通用层当不透明的键用：上限 · 单段预算按它配）：`five_hour` ⇒ `5h` · `seven_day` ⇒ `7d` ·
/// `seven_day_<档>` ⇒ `7d:<档>`（如 `seven_day_opus` ⇒ `7d:opus`）；超额那一档没有键（不算用量窗口）。
pub fn key_of(name: &str) -> Option<String> {
    match name {
        "five_hour" => Some(SLOT_5H.into()),
        "seven_day" => Some(SLOT_7D.into()),
        n => n
            .strip_prefix(SEVEN_DAY_OF)
            .filter(|m| !m.is_empty())
            .map(|m| format!("7d:{m}")),
    }
}

/// [`key_of`] 反过来：窗口键 → 窗口名（硬上限的回包照它标卡在哪）。认不得 ⇒ `None`。
fn name_of_key(key: &str) -> Option<String> {
    match key {
        SLOT_5H => Some("five_hour".into()),
        SLOT_7D => Some("seven_day".into()),
        k => k
            .strip_prefix("7d:")
            .filter(|m| !m.is_empty())
            .map(|m| format!("{SEVEN_DAY_OF}{m}")),
    }
}

fn unified<'h>(headers: &'h [(String, String)], tail: &str) -> Option<&'h str> {
    header(headers, &format!("{PREFIX}{tail}"))
}

fn number(v: Option<&str>) -> Option<f64> {
    v.and_then(|s| s.parse::<f64>().ok())
        .filter(|n| n.is_finite())
}

fn instant(v: Option<&str>) -> Option<u64> {
    number(v).filter(|n| *n >= 0.0).map(|n| n.round() as u64)
}

fn status_of(v: Option<&str>) -> Option<QuotaStatus> {
    match v? {
        "allowed" => Some(QuotaStatus::Allowed),
        "allowed_warning" => Some(QuotaStatus::Warning),
        "rejected" => Some(QuotaStatus::Rejected),
        _ => None,
    }
}

/// 读数过通用层的被拒判法（[`crate::agents::quota_read_of`] 交出去的就是这一形）：金样与上层判据照它读。
#[cfg(any(test, feature = "test-support"))]
pub fn read(status: u16, headers: &[(String, String)], now: u64) -> Option<QuotaReading> {
    crate::agents::judged(reading, status, headers, now)
}

/// 注册表 `DefaultUpstream.quota` 那一格：只读数，被拒与否由通用层判（[`crate::agents::judged`]）。
pub(crate) fn reading(
    _status: u16,
    headers: &[(String, String)],
    _now: u64,
) -> Option<QuotaReading> {
    // 限流器没说话（短时限流的 429 也是这样）⇒ 什么都不记：不是用满，上游那一发原样交下去、claude 自己退避。
    let said = status_of(Some(unified(headers, "status")?));
    let windows = WINDOWS
        .iter()
        .filter_map(|(name, tag)| {
            let w = QuotaWindow {
                name: (*name).to_string(),
                used: number(unified(headers, &format!("{tag}-utilization"))),
                resets_at: instant(unified(headers, &format!("{tag}-reset"))),
                warned_at: number(unified(headers, &format!("{tag}-surpassed-threshold"))),
            };
            (w.used.is_some() || w.resets_at.is_some() || w.warned_at.is_some()).then_some(w)
        })
        .collect();
    let overage = {
        let o = QuotaOverage {
            status: status_of(unified(headers, "overage-status")),
            resets_at: instant(unified(headers, "overage-reset")),
            disabled: unified(headers, "overage-disabled-reason").map(str::to_string),
            in_use: unified(headers, "overage-in-use") == Some("true"),
        };
        (o.status.is_some() || o.resets_at.is_some() || o.disabled.is_some() || o.in_use)
            .then_some(o)
    };
    // 限流器说被拒时卡到被拒的那几窗都重置为止：总的 `reset` 与各窗 `<段>-status: rejected` 的重置取晚的。
    let held = (said == Some(QuotaStatus::Rejected))
        .then(|| {
            WINDOWS
                .iter()
                .filter(|(_, tag)| *tag != "overage")
                .filter(|(_, tag)| {
                    status_of(unified(headers, &format!("{tag}-status")))
                        == Some(QuotaStatus::Rejected)
                })
                .filter_map(|(_, tag)| instant(unified(headers, &format!("{tag}-reset"))))
                .max()
        })
        .flatten();
    let resets_at = instant(unified(headers, "reset")).max(held);
    Some(QuotaReading {
        status: said,
        refused: false,
        limiting: unified(headers, "representative-claim").map(str::to_string),
        resets_at,
        windows,
        overage,
    })
}

/// 余额用完那一种错（Anthropic：402，或任一 4xx 的 `error.type`）。
const BILLING_ERROR: &str = "billing_error";
/// 请求不合要求那一种错：余额用完的那一发也是它（400），只能再看 message。
const INVALID_REQUEST_ERROR: &str = "invalid_request_error";
/// 余额用完那一发 message 里的那一截（不分大小写）。
const CREDIT_BALANCE: &str = "credit balance";
/// 凭据不被认那一种错（403 只在它时算 key 不认；别的 403 是没权限用这一样、key 照样有效）。
const AUTHENTICATION_ERROR: &str = "authentication_error";

/// 扣费的那一发：发消息（`POST /v1/messages`）。数 token（`/v1/messages/count_tokens`，官方说免费）· 批量 · 别的端点答了只证明 key 认得。
const CHARGED_METHOD: &str = "POST";
const CHARGED_PATH: &str = "/v1/messages";

/// 回包体里 `error` 那一格的 `type` 与 `message`（读不懂 ⇒ 都空）。只读这两格。
fn error_of(body: &[u8]) -> (Option<String>, Option<String>) {
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(body) else {
        return (None, None);
    };
    let e = v.get("error");
    let s = |k: &str| {
        e.and_then(|e| e.get(k))
            .and_then(serde_json::Value::as_str)
            .map(str::to_string)
    };
    (s("type"), s("message"))
}

/// ★ 注册表 `DefaultUpstream.outcome` 那一格：Anthropic 回包的含义只在这里读。
/// 体只在 4xx 有（中转原样交的）；带额度头的 429 是订阅号的被拒，照额度读数那一路（[`crate::agents::judged`]），这里说不知道。
pub(crate) fn outcome(r: &Reply<'_>, now: u64) -> Outcome {
    let (kind, message) = error_of(r.body);
    let billing = r.status == 402
        || kind.as_deref() == Some(BILLING_ERROR)
        || (r.status == 400
            && kind.as_deref() == Some(INVALID_REQUEST_ERROR)
            && message
                .as_deref()
                .is_some_and(|m| m.to_ascii_lowercase().contains(CREDIT_BALANCE)));
    match r.status {
        200..=299 => Outcome::Answered {
            charged: r.method == CHARGED_METHOD && r.path == CHARGED_PATH,
        },
        _ if billing => Outcome::Unusable(Unusable::Billing),
        401 => Outcome::Unusable(Unusable::Credentials),
        403 if kind.as_deref() == Some(AUTHENTICATION_ERROR) => {
            Outcome::Unusable(Unusable::Credentials)
        }
        TOO_MANY_REQUESTS if unified(r.headers, "status").is_none() => Outcome::Paused {
            until: retry_at(r.headers, now),
        },
        _ => Outcome::Unknown,
    }
}

/// 说不出卡在哪个窗口时，重置时刻离此刻多远以内标 5 小时那一个（更远标 7 天那一个）。
const FIVE_HOURS: u64 = 5 * 3600;

/// 「用满」回包：照真被拒那一发的形状 —— 429、限流器那一族头说 `rejected`、卡着的窗口与几点重置、`retry-after`、体是 `rate_limit_error`。
/// - 窗口那一格（`representative-claim`）永远带：缺了 claude 认不成「用满」（当成服务端临时限流、退避重试后报错，也不会到点续）。
///   说得出卡在哪个窗口（`key` ＝ 窗口键，见 [`key_of`]）⇒ 照它的原名；说不出 ⇒ 按远近标：5 小时以内 `five_hour`、更远 `seven_day`
///   （只关显示用词，重置时刻照真的）。
/// - `retry-after` ＝ 离重置还有几秒（至少 1）：按量号的 claude 据它决定等到点再发还是当场报错。
/// - 超额那一族不给（缺 ＝ 没有超额兜着，claude 照「用满」处理）；用量比例不给（不编数）。
///
/// claude 照它原生的样子显示「用满 · 几点重置」，开着自动续时到点自己续。
pub(crate) fn limit_reply(reset_at: u64, now: u64, key: Option<&str>) -> LimitReply {
    let at = reset_at.to_string();
    let wait = reset_at.saturating_sub(now).max(1);
    let by_distance = if wait <= FIVE_HOURS { SLOT_5H } else { SLOT_7D };
    let mut headers = vec![
        ("content-type".to_string(), "application/json".to_string()),
        (format!("{PREFIX}status"), "rejected".to_string()),
        (format!("{PREFIX}reset"), at.clone()),
        ("retry-after".to_string(), wait.to_string()),
    ];
    // 卡着的窗口照原名标（`7d:opus` ⇒ `seven_day_opus`，claude 说「Opus limit」）；那个窗口有分窗口的头 ⇒ 一并给它的重置时刻。
    let name = key
        .and_then(name_of_key)
        .or_else(|| name_of_key(by_distance))
        .unwrap_or_default();
    headers.push((format!("{PREFIX}representative-claim"), name.clone()));
    if let Some((_, tail)) = WINDOWS.iter().find(|(n, _)| *n == name) {
        headers.push((format!("{PREFIX}{tail}-reset"), at));
    }
    let body = serde_json::json!({
        "type": "error",
        "error": {"type": "rate_limit_error", "message": "usage limit reached"},
    });
    LimitReply {
        status: "429 Too Many Requests",
        headers,
        body: body.to_string().into_bytes(),
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/agents/claudecode/quota_tests.rs"]
mod tests;
