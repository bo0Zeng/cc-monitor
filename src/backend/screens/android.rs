//! 安卓：模拟器是屏上的一个程序。一块屏是安卓的 ＝ 它的事实里登记了 [`Android`]（adb 的绝对路径 · 模拟器的序列号）；
//! 这里只认那一份 adb，不从 PATH、环境变量或开发调度的目录找。截图 · 点击 · 打字 · 控件树各是一趟有期限的 adb。

use crate::home::Android;
use crate::platform::child::{Child, ChildFail, Deadline};
use crate::platform::fs::Own;
use copy_core::copy_text;
use copy_core::said::Said;
use serde::{Deserialize, Serialize};

/// 截图那一份的声明（同屏截图那一种：写成 PNG、只交路径，不读它）。
const SHOT_DOC: crate::common::own_state::Doc<Vec<u8>> =
    crate::common::own_state::Doc::of(&relay_route_core::SCREEN_SHOT_FILE);

/// 开模拟器要的那份设备 · 这台开不开得了模拟器：平台原语住 `platform::kvm`，这里照原名转出。
pub use crate::platform::kvm::{kvm_ok, KVM};

pub const NOT_ANDROID: &str = "not_android";
pub const ADB_FAILED: &str = "adb_failed";

/// 截图 · 控件树的期限。
pub const LOOK_WITHIN_MS: u64 = 30_000;
/// 点 · 打的期限。
pub const ACT_WITHIN_MS: u64 = 10_000;

/// 控件树的一个节点。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Node {
    pub text: String,
    pub id: String,
    pub desc: String,
    pub class: String,
    /// 左 · 上 · 右 · 下（设备像素）。
    pub bounds: [i32; 4],
    pub clickable: bool,
}

/// 截好的一张（设备像素）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shot {
    pub path: String,
    pub width: u32,
    pub height: u32,
}

/// `input text` 收的那一段：只收可打印 ASCII；空格转 `%s`，shell 特殊字符前加反斜杠（`input` 在设备的 shell 里再拆一回）。
/// 有别的字 ⇒ `None`。
/// 空的一段、带字面 `%s` 的（`input text` 自己把它换成空格，打不出来）⇒ `None`。
pub fn type_arg(text: &str) -> Option<String> {
    if text.is_empty() || text.contains("%s") {
        return None;
    }
    let mut out = String::with_capacity(text.len() * 2);
    for c in text.chars() {
        match c {
            ' ' => out.push_str("%s"),
            '!'..='~' => {
                if !c.is_ascii_alphanumeric()
                    && !matches!(c, '.' | ',' | '-' | '_' | '/' | ':' | '@' | '+' | '=')
                {
                    out.push('\\');
                }
                out.push(c);
            }
            _ => return None,
        }
    }
    Some(out)
}

/// PNG 头里的宽高（不是 PNG ⇒ `None`）。
pub fn png_size(b: &[u8]) -> Option<(u32, u32)> {
    const SIG: &[u8] = b"\x89PNG\r\n\x1a\n";
    if b.len() < 24 || &b[..8] != SIG || &b[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(b[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(b[20..24].try_into().ok()?);
    Some((w, h))
}

/// 解析 `uiautomator dump` 的 XML：每个 `<node …>` 取几格属性；只留有文字 · id · 描述或可点的。
pub fn parse_tree(xml: &str) -> Vec<Node> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(at) = rest.find("<node") {
        rest = &rest[at + 5..];
        let end = tag_end(rest);
        let tag = &rest[..end];
        rest = &rest[end..];
        let attrs = attrs_of(tag);
        let get = |k: &str| {
            attrs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| unescape(v))
                .unwrap_or_default()
        };
        let n = Node {
            text: get("text"),
            id: get("resource-id"),
            desc: get("content-desc"),
            class: get("class"),
            bounds: bounds_of(&get("bounds")).unwrap_or_default(),
            clickable: get("clickable") == "true",
        };
        if n.clickable || !n.text.is_empty() || !n.id.is_empty() || !n.desc.is_empty() {
            out.push(n);
        }
    }
    out
}

/// 标签到 `>` 为止（引号里的 `>` 不算）。
fn tag_end(s: &str) -> usize {
    let mut quoted = false;
    for (i, c) in s.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '>' if !quoted => return i,
            _ => {}
        }
    }
    s.len()
}

/// 一个标签里的属性，照先后一对一对读（`名="值"`，值整段跳过：值里写着别的属性名也不会认错）；值未还原实体。
fn attrs_of(tag: &str) -> Vec<(&str, &str)> {
    let mut out = Vec::new();
    let mut rest = tag;
    while let Some(eq) = rest.find("=\"") {
        let name = rest[..eq].trim().trim_start_matches('/').trim();
        let after = &rest[eq + 2..];
        let Some(close) = after.find('"') else { break };
        out.push((name, &after[..close]));
        rest = &after[close + 1..];
    }
    out
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(semi) = rest.find(';') else { break };
        let ent = &rest[1..semi];
        let c = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => ent
                .strip_prefix("#x")
                .or_else(|| ent.strip_prefix("#X"))
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| ent.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match c {
            Some(c) => {
                out.push(c);
                rest = &rest[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// `[l,t][r,b]` ⇒ 四个数。
fn bounds_of(s: &str) -> Option<[i32; 4]> {
    let nums: Vec<i32> = s
        .split(|c: char| !(c.is_ascii_digit() || c == '-'))
        .filter(|p| !p.is_empty())
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    nums.try_into().ok()
}

/// 这块屏登记的安卓：屏不在 ⇒ `no_screen`；没登记 ⇒ `not_android`。
fn registered(own: &Own, id: &str) -> Result<Android, Said> {
    let Some(facts) = crate::home::find(own, id) else {
        return Err(Said::new(
            "no_screen",
            copy_text("beScreens.screen.none", &[("id", id)]),
        ));
    };
    facts.android.ok_or_else(|| {
        Said::new(
            NOT_ANDROID,
            copy_text("beScreens.android.notAndroid", &[("id", id)]),
        )
    })
}

/// 点 · 打之前过接手门：别人持有 ⇒ `held_elsewhere`（同 `screen-act`）。
fn not_held(own: &Own, id: &str) -> Result<(), Said> {
    if crate::hold::held(own, id) {
        return Err(Said::new(
            "held_elsewhere",
            copy_text("beScreens.hold.elsewhere", &[("id", id)]),
        ));
    }
    Ok(())
}

/// 跑一趟 `adb -s <serial> …`（挪到阻塞池），交回标准输出；退非 0 ⇒ `adb_failed`（原话带它的 stderr）；到期 ⇒ `timed_out`。
async fn adb(a: &Android, args: Vec<String>, within_ms: u64) -> Result<Vec<u8>, Said> {
    let a = a.clone();
    let joined = tokio::task::spawn_blocking(move || adb_blocking(&a, &args, within_ms)).await;
    joined.map_err(|e| {
        Said::with_raw(copy_text("beScreens.android.adbFailed", &[]), e).coded(ADB_FAILED)
    })?
}

pub(crate) fn adb_blocking(a: &Android, args: &[String], within_ms: u64) -> Result<Vec<u8>, Said> {
    #[expect(
        clippy::disallowed_methods,
        reason = "安卓的看与动经事实里登记的那份 adb（只这一处）：程序是登记的绝对路径，参数照四样动作拼"
    )]
    let c = Child::new(&a.adb).arg("-s").arg(&a.serial).args(args);
    match c.run(Deadline::millis(within_ms)) {
        Ok(out) if out.status.success() => Ok(out.stdout),
        Ok(out) => Err(Said::with_raw(
            copy_text("beScreens.android.adbFailed", &[]),
            String::from_utf8_lossy(&out.stderr).trim(),
        )
        .coded(ADB_FAILED)),
        Err(e @ ChildFail::TimedOut { .. }) => Err(e
            .into_cmd_err(ADB_FAILED, |_| String::new())
            .recoded("timed_out")),
        Err(e) => {
            Err(Said::with_raw(copy_text("beScreens.android.adbFailed", &[]), e).coded(ADB_FAILED))
        }
    }
}

fn words(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

/// 截一张：存进家的 `shots/<时刻>.png`，回路径与宽高。
pub async fn shot(own: &Own, id: &str) -> Result<Shot, Said> {
    let a = registered(own, id)?;
    let png = adb(&a, words(&["exec-out", "screencap", "-p"]), LOOK_WITHIN_MS).await?;
    let Some((width, height)) = png_size(&png) else {
        return Err(Said::new(
            ADB_FAILED,
            copy_text(
                "beScreens.android.notPng",
                &[("len", &png.len().to_string())],
            ),
        ));
    };
    let dir = crate::home::shots_of(own, id)?;
    let path = dir.join(&format!("{}.png", crate::common::time::now_ms()))?;
    let held = own.lock(&dir)?;
    own.write(&path, &held, &png)?;
    tracing::debug!(
        "安卓截了一张：{}（{}）",
        path.as_path().display(),
        SHOT_DOC.rel
    );
    Ok(Shot {
        path: path.as_path().display().to_string(),
        width,
        height,
    })
}

/// 点一下（设备像素）。
pub async fn tap(own: &Own, id: &str, x: u32, y: u32) -> Result<(), Said> {
    let a = registered(own, id)?;
    not_held(own, id)?;
    let args = vec![
        "shell".into(),
        "input".into(),
        "tap".into(),
        x.to_string(),
        y.to_string(),
    ];
    adb(&a, args, ACT_WITHIN_MS).await.map(|_| ())
}

/// 打一段字（只收非空、不带字面 `%s` 的可打印 ASCII，别的 ⇒ `bad_args`、不调 adb）。
pub async fn type_text(own: &Own, id: &str, text: &str) -> Result<(), Said> {
    let a = registered(own, id)?;
    let Some(arg) = type_arg(text) else {
        return Err(Said::new(
            "bad_args",
            copy_text("beScreens.android.badText", &[]),
        ));
    };
    not_held(own, id)?;
    let args = vec!["shell".into(), "input".into(), "text".into(), arg];
    adb(&a, args, ACT_WITHIN_MS).await.map(|_| ())
}

/// 读控件树。
pub async fn tree(own: &Own, id: &str) -> Result<Vec<Node>, Said> {
    let a = registered(own, id)?;
    let out = adb(
        &a,
        words(&["exec-out", "uiautomator", "dump", "/dev/tty"]),
        LOOK_WITHIN_MS,
    )
    .await?;
    let xml = String::from_utf8_lossy(&out);
    // 界面正换着的那一瞬 uiautomator 退 0、只吐一句错：没有那一层就照实交回它说的。
    if !xml.contains("<hierarchy") {
        return Err(
            Said::with_raw(copy_text("beScreens.android.noTree", &[]), xml.trim())
                .coded(ADB_FAILED),
        );
    }
    Ok(parse_tree(&xml))
}
