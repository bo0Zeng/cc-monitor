//! translate 那几条命令共用的两样：码表 · 本机那一半挪到阻塞池（问哪台由请求信封定，分派那一处转那台）。

use crate::wire::typed;
use copy_core::said::Said;

typed::codes! {
    /// translate 那几条的码。
    pub enum TranslateErr {
        Failed = "failed",
    }
}

/// 本体回的那一句 ⇒ 码表（表外的归 `failed`）。
pub(crate) fn of(s: Said) -> TranslateErr {
    typed::of_fail_said(s, TranslateErr::Failed, |_| None)
}

/// 本机那一半挪到阻塞池上跑（读写盘）。
pub(crate) async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, Said> + Send + 'static,
) -> Result<T, Said> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| Said::with_raw(copy_core::copy_text("beTranslate.task.failed", &[]), e))?
}
