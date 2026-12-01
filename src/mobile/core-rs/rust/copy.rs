//! 手机写字的那几样（取文 ＋ 插值 · 短时长 · 会走的钟 · 复制详情的正文；大小由后端写好交来）直接调 `copy-core`，
//! Kotlin 那一侧是 `Core.copyTextFlat` · `Core.shortDuration` · `Core.clock` · `Core.detailBody`。

use jni::objects::{JClass, JObject, JObjectArray, JString};
use jni::sys::{jlong, jstring};
use jni::JNIEnv;

use crate::{guarded, guarded_text, new_jstring, string};

/// 取文：参数按「名 · 值 · 名 · 值 …」平铺交进来。
fn text(key: &str, flat: &[String]) -> String {
    let args: Vec<(&str, &str)> = flat
        .chunks_exact(2)
        .map(|p| (p[0].as_str(), p[1].as_str()))
        .collect();
    copy_core::copy_text(key, &args)
}

/// 负的毫秒按 0。
fn ms(v: jlong) -> u64 {
    u64::try_from(v).unwrap_or(0)
}

pub(crate) fn strings(env: &mut JNIEnv, arr: &JObjectArray) -> Vec<String> {
    let n = env.get_array_length(arr).unwrap_or(0);
    (0..n)
        .map(|i| {
            env.get_object_array_element(arr, i)
                .ok()
                .and_then(|o| string(env, &JString::from(o)))
                .unwrap_or_default()
        })
        .collect()
}

/// `Core.copyTextFlat(key, args)`。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_copyTextFlat<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    key: JString<'l>,
    args: JObjectArray<'l>,
) -> jstring {
    guarded_text(&mut env, |env| {
        let key = string(env, &key).unwrap_or_default();
        let flat = strings(env, &args);
        text(&key, &flat)
    })
}

/// `Core.shortDuration(ms)`。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_shortDuration<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    v: jlong,
) -> jstring {
    guarded_text(&mut env, |_| copy_core::short_duration(ms(v)))
}

/// `Core.clock(text, from, to, now)`：`to` 是 Kotlin 的 `Long?`（装箱的 `java.lang.Long`；null ⇒ 照此刻 `now`）。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_clock<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    text: JString<'l>,
    from: jlong,
    to: JObject<'l>,
    now: jlong,
) -> jstring {
    guarded_text(&mut env, |env| {
        let text = string(env, &text).unwrap_or_default();
        let to = if to.is_null() {
            None
        } else {
            env.call_method(&to, "longValue", "()J", &[])
                .and_then(|v| v.j())
                .ok()
        };
        copy_core::clock(&text, from, to, now)
    })
}

/// ［复制详情］放进剪贴板的那一段：详情缺 · 空 · 只有空白 ⇒ `None`（那颗不画）；否则 `copy_core::detail::one`（那一句 ＋ 换行 ＋ 详情）。
fn detail_body(said: &str, detail: Option<&str>) -> Option<String> {
    detail
        .filter(|d| !d.trim().is_empty())
        .map(|d| copy_core::detail::one(said, d))
}

/// `Core.detailBody(said, detail)`：回 `String?`，没有那一段 ⇒ null。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_detailBody<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    said: JString<'l>,
    detail: JString<'l>,
) -> jstring {
    guarded(std::ptr::null_mut(), || {
        let said = string(&mut env, &said).unwrap_or_default();
        let detail = string(&mut env, &detail);
        match detail_body(&said, detail.as_deref()) {
            Some(body) => new_jstring(&env, body),
            None => std::ptr::null_mut(),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::detail_body;

    #[test]
    fn a_blank_or_missing_detail_gives_no_body_and_a_real_one_is_said_then_detail() {
        assert_eq!(detail_body("没成", None), None);
        assert_eq!(detail_body("没成", Some("")), None);
        assert_eq!(detail_body("没成", Some(" \n\t")), None);
        assert_eq!(
            detail_body("没成", Some("码：x")).as_deref(),
            Some("没成\n码：x")
        );
    }
}
