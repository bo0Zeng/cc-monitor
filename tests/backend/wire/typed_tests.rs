//! typed 命令的两份生成物由类型现算，一个功能一份（照 `registry::FEATURES`）：形状指纹表（`src/common/cmd-wire/src/shapes/<功能>.rs`，`shapes/mod.rs` 拼成全表，后端 hello 交出去、客户端拿来比）·
//! 界面那张命令表（`src/frontend/ui/generated/<功能>/TypedCommands.ts`：命令名 ⇒ 入参 · 回包 · 码；`generated/TypedCommands.ts` 并成一张）。
//! 另写一份插件表（`src/frontend/ui/generated/Plugins.ts`：登记处每个插件的名字 · 档，次序照登记处），手机的 `Plugin` · `OptionalPlugin` 照它生成。
//! 跟盘上那几份不一样 ⇒ 重写盘上那几份、并红（提交新的那几份）。
//! 读登记表（主 crate 的 `commands_in(FEATURES)`）⇒ 挂主 crate（`cross/wire.rs`）；形状那一套住 `wire::typed::test_support`。

use crate::wire::typed::test_support::Shape;
use crate::wire::typed::Codes;

/// 走登记表跑一条命令（同分派那一层：写句柄是测试档那一份；异步档在当场起的运行时上等它）。各族的测试经它问。
pub(crate) fn ask(cmd: &str, args: serde_json::Value) -> crate::wire::spec::Outcome {
    let spec =
        crate::stream::inbound::registry::commands_in(crate::stream::inbound::registry::FEATURES)
            .find(|s| s.name == cmd)
            .unwrap_or_else(|| panic!("`{cmd}` 不在登记表里"));
    let req = crate::wire::Request {
        id: "t".to_string(),
        cmd: cmd.to_string(),
        args,
        ..Default::default()
    };
    let own = crate::platform::fs::Own::for_tests();
    match crate::wire::spec::invoke(spec.run, &crate::stream::inbound::hands(Some(&own))) {
        Some(crate::wire::spec::Prepared::Blocking(f)) => f(req),
        Some(crate::wire::spec::Prepared::Async(f)) => {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("起运行时")
                .block_on(f(req))
        }
        None => panic!("`{cmd}` 是帧面硬臂，不经登记表跑"),
    }
}

/// 登记表里每条 typed 命令与它的形状，按命令名排。
fn typed() -> Vec<(&'static str, Shape)> {
    let mut v: Vec<(&'static str, Shape)> =
        crate::stream::inbound::registry::commands_in(crate::stream::inbound::registry::FEATURES)
            .map(|s| {
                (
                    s.name,
                    Shape {
                        uncancellable: s.run.blocking(),
                        ..s.run.shape()
                    },
                )
            })
            .collect();
    v.sort_by_key(|(n, _)| *n);
    v
}

/// 手机发出去的每条命令的入参（跨语言金样，手机那一侧 `SentRequestsTest` 照它每个拼入参的口写）：逐份照那条命令的入参类型解得开。
/// 金样里的命令都得是登记表里的 typed 命令。
#[test]
fn every_request_the_mobile_sends_decodes_by_that_commands_args_type() {
    let golden: std::collections::BTreeMap<String, Vec<serde_json::Value>> = serde_json::from_str(
        include_str!("../../__fixtures__/mobile-requests.golden.json"),
    )
    .expect("mobile-requests.golden.json 解不开");
    assert!(golden.len() > 20, "金样里没几条命令 —— 本条在空转");
    let rows = typed();
    let mut bad = Vec::new();
    for (cmd, sent) in &golden {
        let Some((_, shape)) = rows.iter().find(|(n, _)| n == cmd) else {
            bad.push(format!("{cmd}：登记表里没有这条 typed 命令"));
            continue;
        };
        for args in sent {
            if let Err(why) = (shape.decode)(args) {
                bad.push(format!("{cmd} {args}：{why}"));
            }
        }
    }
    assert!(
        bad.is_empty(),
        "手机发的入参照后端入参类型解不开：\n{}",
        bad.join("\n")
    );
}

/// 现算的那一份与盘上的比；不一样 ⇒ 写成现算的那一份、红。
/// 现算的那几份与盘上的比；不一样的逐份写成现算的那一份，有一份不一样就红。
fn fresh(files: &[(String, String)]) {
    let root = guard_core::addr::repo_root();
    let mut stale = Vec::new();
    for (rel, want) in files {
        let path = root.join(rel);
        let got = std::fs::read_to_string(&path).unwrap_or_default();
        if &got != want {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).unwrap();
            }
            std::fs::write(&path, want).unwrap();
            stale.push(format!("`{rel}`"));
        }
    }
    assert!(
        stale.is_empty(),
        "{} 跟类型对不上，已按类型重写：提交新的那几份",
        stale.join(" · ")
    );
}

/// 每个功能登的、照命令名排的那几条 typed 命令：（功能名, 那几行）。照 `FEATURES` 的先后。
fn typed_by_feature() -> Vec<(&'static str, Vec<(&'static str, Shape)>)> {
    let mut rows = typed();
    let parts: Vec<_> = crate::stream::inbound::registry::FEATURES
        .iter()
        .map(|f| {
            let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut rows)
                .into_iter()
                .partition(|(n, _)| f.commands.iter().any(|s| s.name == *n));
            rows = rest;
            (f.name, mine)
        })
        .collect();
    assert!(
        rows.is_empty(),
        "这几条 typed 命令不在任何一个功能名下：{:?}",
        rows.iter().map(|(n, _)| n).collect::<Vec<_>>()
    );
    parts
}

/// 一个功能那一份形状表在 cmd-wire 里的文件（仓根相对）。
fn shapes_part(feature: &str) -> String {
    format!("src/common/cmd-wire/src/shapes/{feature}.rs")
}

/// 一个功能那一份界面命令表（仓根相对）。
fn commands_part(feature: &str) -> String {
    format!("src/frontend/ui/generated/{feature}/TypedCommands.ts")
}

#[test]
fn the_shapes_table_is_what_the_types_say() {
    let parts = typed_by_feature();
    assert!(
        parts.iter().any(|(_, rows)| !rows.is_empty()),
        "登记表里一条 typed 命令都没有 —— 本条在空转"
    );
    let mut files = Vec::new();
    for (feature, rows) in &parts {
        let mut table = String::new();
        let mut stuck = String::new();
        for (name, shape) in rows {
            table.push_str(&format!("    (\"{name}\", \"{}\"),\n", shape.fingerprint()));
            if shape.uncancellable {
                stuck.push_str(&format!("    \"{name}\",\n"));
            }
        }
        files.push((
            shapes_part(feature),
            format!(
                "//! 功能 `{feature}` 登的 typed 命令的形状指纹（拼成全表的那一步在 `mod.rs`）。\n\
//! 🔴 由后端判据 `the_shapes_table_is_what_the_types_say`（`tests/backend/wire/typed_tests.rs`）从类型现算写出（不一致就重写这份并红）：别手改。\n\
\n\
/// `(命令, 形状指纹)`，按命令名排。\n\
pub const SHAPES: &[(&str, &str)] = &[\n{table}];\n\
\n\
/// 开跑之后撤不动的那几条（阻塞档），按命令名排。\n\
pub const UNCANCELLABLE: &[&str] = &[\n{stuck}];\n"
            ),
        ));
    }
    // `mod` 照名字排（rustfmt 的排法）；拼的先后照登记处。
    let mut names: Vec<&str> = parts.iter().map(|(f, _)| *f).collect();
    names.sort_unstable();
    let mods: String = names.iter().map(|f| format!("mod {f};\n")).collect();
    let shapes: String = parts
        .iter()
        .map(|(f, _)| format!("    {f}::SHAPES,\n"))
        .collect();
    let stuck: String = parts
        .iter()
        .map(|(f, _)| format!("    {f}::UNCANCELLABLE,\n"))
        .collect();
    files.push((
        "src/common/cmd-wire/src/shapes/mod.rs".to_string(),
        format!(
            "//! 每条 typed 命令的形状指纹：入参 · 回包的 TS 声明（连同它们引到的每个类型）＋ 错误码，合起来的 FNV-1a 32 位，8 位十六进制。\n\
//! 一个功能一份（`<功能>.rs`），这里照登记处的先后在编译期拼成两张平表。\n\
//! 🔴 由后端判据 `the_shapes_table_is_what_the_types_say`（`tests/backend/wire/typed_tests.rs`）从类型现算写出（不一致就重写这几份并红）：别手改。\n\
\n\
{mods}\n\
const SHAPE_PARTS: &[&[(&str, &str)]] = &[\n{shapes}];\n\
\n\
const STUCK_PARTS: &[&[&str]] = &[\n{stuck}];\n\
\n\
/// `(命令, 形状指纹)`：按功能（登记处的先后）、功能里按命令名排。指纹里算进了撤不撤得动（见 [`UNCANCELLABLE`]）。\n\
pub const SHAPES: &[(&str, &str)] = &join_pairs::<{{ count(SHAPE_PARTS) }}>(SHAPE_PARTS);\n\
\n\
/// typed 命令里开跑之后撤不动的那几条（阻塞档），排法同 [`SHAPES`]。客户端撤单时读本侧这一份：指纹对得上才会发，对上了两边必然一致。\n\
pub const UNCANCELLABLE: &[&str] = &join_names::<{{ count(STUCK_PARTS) }}>(STUCK_PARTS);\n\
\n\
/// 这条命令在本份编进来的形状指纹；不是 typed 命令 ⇒ `None`。\n\
pub fn shape_of(cmd: &str) -> Option<&'static str> {{\n    SHAPES.iter().find(|(c, _)| *c == cmd).map(|(_, h)| *h)\n}}\n\
\n\
const fn count<T>(parts: &[&[T]]) -> usize {{\n    let (mut n, mut i) = (0, 0);\n    while i < parts.len() {{\n        n += parts[i].len();\n        i += 1;\n    }}\n    n\n}}\n\
\n\
const fn join_pairs<const N: usize>(\n    parts: &[&[(&'static str, &'static str)]],\n) -> [(&'static str, &'static str); N] {{\n    let mut out = [(\"\", \"\"); N];\n    let (mut i, mut k) = (0, 0);\n    while i < parts.len() {{\n        let mut j = 0;\n        while j < parts[i].len() {{\n            out[k] = parts[i][j];\n            k += 1;\n            j += 1;\n        }}\n        i += 1;\n    }}\n    out\n}}\n\
\n\
const fn join_names<const N: usize>(parts: &[&[&'static str]]) -> [&'static str; N] {{\n    let mut out = [\"\"; N];\n    let (mut i, mut k) = (0, 0);\n    while i < parts.len() {{\n        let mut j = 0;\n        while j < parts[i].len() {{\n            out[k] = parts[i][j];\n            k += 1;\n            j += 1;\n        }}\n        i += 1;\n    }}\n    out\n}}\n"
        ),
    ));
    fresh(&files);
}

/// 一个 TS 类型名里要 import 的那几个具名类型（`null` · 内联的不用）：本身就是一份声明的；带类型参数的（`SyncPatch<A, B>`）⇒ 打头那个 ＋ 每个参数里具名的。
fn named_in(t: &str, decls: &[(String, String)]) -> Vec<String> {
    t.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|tok| !tok.is_empty())
        .filter(|tok| {
            decls
                .iter()
                .any(|(n, _)| n == tok || n.starts_with(&format!("{tok}<")))
        })
        .map(str::to_string)
        .collect()
}

#[test]
fn the_ui_command_map_is_what_the_types_say() {
    let parts = typed_by_feature();
    let mut files: Vec<(String, String)> = parts
        .iter()
        .map(|(feature, rows)| (commands_part(feature), ui_command_part(feature, rows)))
        .collect();
    let pascal = |f: &str| {
        let mut c = f.chars();
        c.next()
            .map(|h| h.to_uppercase().chain(c).collect::<String>())
            .unwrap_or_default()
    };
    let imports: String = parts
        .iter()
        .map(|(f, _)| {
            let p = pascal(f);
            format!("import type {{ TypedCommands as {p}Commands, RefusalData as {p}Refusal }} from \"./{f}/TypedCommands\";\n")
        })
        .collect();
    let joined = |suffix: &str| {
        parts
            .iter()
            .map(|(f, _)| format!("{}{suffix}", pascal(f)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    files.push((
        "src/frontend/ui/generated/TypedCommands.ts".to_string(),
        format!(
            "// This file was generated by src/backend/wire/typed.rs（判据 `typed::tests::the_ui_command_map_is_what_the_types_say` 从类型现算写出）. Do not edit this file manually.\n\
{imports}\n\
/** typed 帧命令：命令名 ⇒ 入参 · 回包 · 它自己会回的码。一个功能一份（`./<功能>/TypedCommands`），这里并成一张。 */\n\
export interface TypedCommands extends {} {{}}\n\
\n\
/** 拒绝信封里带 `data` 的码 ⇒ 那一份 `data` 的类型；各功能那一份并成一张。 */\n\
export interface RefusalData extends {} {{}}\n",
            joined("Commands"),
            joined("Refusal")
        ),
    ));
    files.push((
        "src/frontend/ui/generated/Plugins.ts".to_string(),
        plugins_ts(),
    ));
    fresh(&files);
}

/// 登记处编进来的插件表（`generated/Plugins.ts`）：每个插件一行 `{name, tier}`，次序照 `FEATURES`；手机的 `Plugin` · `OptionalPlugin` 照它生成。
fn plugins_ts() -> String {
    let rows: String = crate::stream::inbound::registry::FEATURES
        .iter()
        .map(|f| {
            let tier = serde_json::to_value(f.tier).expect("Tier 写得成 JSON");
            format!(
                "  {{ name: \"{}\", tier: \"{}\" }},\n",
                f.name,
                tier.as_str().expect("Tier 是一个词")
            )
        })
        .collect();
    format!(
        "// This file was generated by src/backend/wire/typed.rs（判据 `typed::tests::the_ui_command_map_is_what_the_types_say` 照登记处 `FEATURES` 现算写出）. Do not edit this file manually.\n\
import type {{ Tier }} from \"./machines/Tier\";\n\
\n\
/** 登记处编进来的插件：名字 · 档，次序照登记处。 */\n\
export const PLUGINS = [\n{rows}] as const satisfies readonly {{ name: string; tier: Tier }}[];\n\
\n\
/** 插件名。 */\n\
export type PluginName = (typeof PLUGINS)[number][\"name\"];\n\
\n\
/** 标了可选（按台开关）的插件名。 */\n\
export type OptionalPlugin = Extract<(typeof PLUGINS)[number], {{ tier: \"optional\" }}>[\"name\"];\n"
    )
}

/// 一个类型名（`named_in` 取出来的那一截）在生成物目录的哪个子目录：照 ts-rs 的落点（`Shape::homes`，键可能带类型参数）。
fn home_of<'a>(t: &str, shape: &'a Shape) -> &'a str {
    shape
        .homes
        .iter()
        .find(|(n, _)| *n == t || n.starts_with(&format!("{t}<")))
        .map(|(_, h)| h.as_str())
        .unwrap_or_else(|| panic!("`{t}` 不知道落在生成物目录哪里"))
}

/// 一个功能那一份界面命令表的正文（它住 `generated/<feature>/`；引的类型照各自的落点写相对路径）。
fn ui_command_part(feature: &str, rows: &[(&'static str, Shape)]) -> String {
    let mut imports = std::collections::BTreeMap::new();
    let mut take = |names: Vec<String>, shape: &Shape| {
        for t in names {
            let home = home_of(&t, shape).to_string();
            imports.insert(t, home);
        }
    };
    let mut body = String::new();
    let mut data = String::new();
    for (name, shape) in rows {
        for t in [&shape.req, &shape.reply] {
            take(named_in(t, &shape.decls), shape);
        }
        let codes = shape
            .codes
            .iter()
            .map(|c| format!("\"{c}\""))
            .collect::<Vec<_>>()
            .join(" | ");
        body.push_str(&format!(
            "  \"{name}\": {{ req: {}; reply: {}; code: {codes} }};\n",
            shape.req, shape.reply
        ));
        if !shape.data.is_empty() {
            let per: Vec<String> = shape
                .data
                .iter()
                .map(|(code, ty)| {
                    take(named_in(ty, &shape.decls), shape);
                    format!("\"{code}\": {ty}")
                })
                .collect();
            data.push_str(&format!("  \"{name}\": {{ {} }};\n", per.join("; ")));
        }
    }
    let imports: String = imports
        .iter()
        .map(|(t, home)| {
            let at = match home.as_str() {
                "" => format!("../{t}"),
                h if h == feature => format!("./{t}"),
                h => format!("../{h}/{t}"),
            };
            format!("import type {{ {t} }} from \"{at}\";\n")
        })
        .collect();
    format!(
        "// This file was generated by src/backend/wire/typed.rs（判据 `typed::tests::the_ui_command_map_is_what_the_types_say` 从类型现算写出）. Do not edit this file manually.\n\
{imports}\n\
/** typed 帧命令：命令名 ⇒ 入参 · 回包 · 它自己会回的码（`bad_args` 恒在：入参解不出来）。 */\n\
export interface TypedCommands {{\n{body}}}\n\
\n\
/** 拒绝信封里带 `data` 的码 ⇒ 那一份 `data` 的类型（随那条命令的形状指纹核过）；表里没有的码不带 `data`。 */\n\
export interface RefusalData {{\n{data}}}\n"
    )
}

/// 外层命令那道边界：下层（经资产域那扇门交上来的）回了这一条码表里没有的码 ⇒ 落这一条自己的那一格失败（`fallback`），
/// 那一句照旧，原码与原话进原话（复制详情）；码表里有的照交。
#[test]
fn a_code_the_outer_table_lacks_lands_on_that_commands_own_failure() {
    crate::wire::typed::codes! {
        enum OuterErr {
            IoFailed = "io_failed",
        }
    }
    let kept = crate::wire::typed::of_fail(
        crate::common::said::Said::new("io_failed", "读不了"),
        OuterErr::IoFailed,
    )
    .into_said();
    assert_eq!(
        (kept.code.as_deref(), kept.said.as_str()),
        (Some("io_failed"), "读不了")
    );
    assert_eq!(kept.raw, None);

    let lower = crate::common::said::Said::new("not_dir", "那不是一个目录")
        .and_raw(Some("ENOTDIR (os error 20)"));
    let f = crate::wire::typed::of_fail(lower, OuterErr::IoFailed).into_said();
    assert_eq!(
        f.code.as_deref(),
        Some("io_failed"),
        "码表里没有的码不上信封"
    );
    assert_eq!(f.said, "那不是一个目录");
    assert_eq!(
        f.raw.as_deref(),
        Some("not_dir: 那不是一个目录\nENOTDIR (os error 20)"),
        "原码与原话进原话"
    );
}

/// 契约错拒绝体不带出调用方给的原值（特别是哨兵串 / 秘密）。
#[test]
fn take_bad_args_omits_sentinel_value_from_rejection() {
    #[derive(serde::Deserialize, Debug)]
    struct DummyReq {
        #[expect(dead_code, reason = "只为反序列化那一下按类型拒，值没人读")]
        port: u16,
    }
    let sentinel = "SENTINEL_SECRET_VALUE_12345";
    let args = serde_json::json!({ "port": sentinel });
    let fail = crate::wire::typed::take::<DummyReq>(&args).expect_err("should fail");
    let rejection = format!(
        "code={} message={} raw={:?}",
        cmd_wire::failed::Failed::code_or_fallback(fail.code.clone()),
        fail.said,
        fail.raw
    );
    assert!(
        !rejection.contains(sentinel),
        "拒绝体中泄露了哨兵串：{rejection}"
    );
}

/// 读者那几处（相对仓根）：界面 TS · 手机 Kotlin · 壳 / 文件窗口 / 手机核心 / 端核心的 Rust · 给 AI 读的说明与脚本。
/// 不算：生成物（`generated/` · `gen/`）与测试。
const READERS: &[(&str, &[&str])] = &[
    ("src/frontend/ui", &["ts", "tsx"]),
    ("src/mobile", &["kt"]),
    ("src/frontend/shell", &["rs"]),
    ("src/frontend/filewin", &["rs"]),
    ("src/mobile/core-rs", &["rs"]),
    ("src/common/face-core", &["rs"]),
    ("src/common/batch-core", &["rs"]),
    ("src/common/chunk-core", &["rs"]),
    ("src/common/pick-core", &["rs"]),
];
/// 给 AI 读的那一处：任何位置出现都算（说明里点名一格就是在叫 AI 读它）。
const PROSE: &str = "src/shared";
const SKIP_DIRS: &[&str] = &[
    "generated",
    "gen",
    "test",
    "tests",
    "androidTest",
    "testing",
    "node_modules",
    "build",
    "target",
    ".gradle",
];

/// ts-rs 导出的线上类型那几份的头一行（整行相等才算）。
const TS_RS_HEAD: &str =
    "// This file was generated by [ts-rs](https://github.com/Aleph-Alpha/ts-rs). Do not edit this file manually.";

/// 读者不在上面那几处的格：`(类型, 格, 谁读)`。只许四种读者：对端后端（后端问后端那几条命令的回包 / 入参）·
/// 原样往返（客户端拿到原样交回后端）· 拨号层（`src/comms/ssh-dial`）· agent 经 ccm 命令行（界面不发、只给 agent 的那几格）。
const ELSEWHERE: &[(&str, &str, &str)] = &[
    ("RotationTryReply", "useNowRefused", "agent 经 ccm 命令行：`rotation-try` 试「现在用这个号」不可用时带恢复时刻（faces/accounts/rotation/rotation_try_face.rs）；界面不发这一问"),
    ("RotationViewReq", "sawChanged", "agent 经 ccm 命令行：`rotation-view` 只取换过号的那几条记录（faces/accounts/rotation/rotation_view_face.rs）；界面不交这一格"),
    ("AndroidNode", "bounds","agent 经 ccm 命令行：`android-tree` 每个控件的框，点控件照它算中心（control/screens/mod.rs）"),
    ("ScreenUntil", "quiet_ms", "agent 经 ccm 命令行：`screen-wait` 等画面不再变多久（screens/act.rs）"),
    ("ScreenUntil", "tolerance", "agent 经 ccm 命令行：`screen-wait` 像这张图的容差（screens/act.rs）"),
    ("ScreenShot", "given", "agent 经 ccm 命令行：`screen-shot` 带 give 时交没交给开屏那条会话（control/screens/mod.rs）；界面一格只照命令成没成"),
    ("ScreenRow", "openedMs", "agent 经 ccm 命令行：`screen-list` 每块屏几时开；界面那一格读它之前只有命令行读"),
    ("ScreenHandsRow", "stepsPath", "agent 经 ccm 命令行：`screen-hands` 那一份 steps.json 在哪（control/screens/mod.rs）；界面一格不列录制"),
    ("ScreenHandsRow", "sopPath", "agent 经 ccm 命令行：`screen-hands` 那一份 sop.md 在哪（control/screens/mod.rs）；界面一格不列录制"),
    ("CcmSkillInstalled", "recordFailed", "对端后端：`ccm-skill-install` 问的那台（assets/hub.rs）"),
    ("CcmSkillInstalled", "backups", "对端后端：`ccm-skill-install` 问的那台（assets/hub.rs）"),
    ("SkillApplied", "chmodFailed", "对端后端：`skill-install-apply` 问的那台（assets/hub.rs）"),
    ("SkillApplied", "recordFailed", "对端后端：`skill-install-apply` 问的那台（assets/hub.rs）"),
    ("McpApplied", "recordFailed", "对端后端：`mcp-sync-apply` 问的那台（assets/hub.rs）"),
    ("HistoryListingHead", "annotations", "对端后端：`history-listing` 问的那台照它出行（history/history_list.rs）"),
    ("HistoryListingHead", "annotationsNotice", "对端后端：`history-listing` 问的那台（history/history_list.rs）"),
    ("HistoryRawRow", "launchTab", "对端后端：`history-listing` 问的那台出启动 tab 那一格（history/history_list.rs）"),
    ("HistoryRawRow", "housed", "对端后端：`history-listing` 问的那台照这一格（那台判好的宿主）造清单脸（history/history_list.rs::answer_from）"),
    ("Entry", "resumeWith", "对端后端：`history-listing` 带的注解表，问的那台读（history/history_annotations.rs）"),
    ("CatalogMachine", "projectDirs", "对端后端：资产目录两台互拉互推（assets/asset_catalog.rs）"),
    ("CatalogMachine", "seenAt", "对端后端：资产目录两台互拉互推（assets/asset_catalog.rs）"),
    ("CatalogMachine", "sharedMcp", "对端后端：资产目录两台互拉互推（assets/asset_catalog.rs）"),
    ("SshConnection", "clientAddr", "原样往返：`session-terminals` 的终端原样交回 `terminal-processes`（dial/terminal_processes.rs）"),
    ("SshConnection", "clientPort", "原样往返：`session-terminals` 的终端原样交回 `terminal-processes`（dial/terminal_processes.rs）"),
    ("SshConnection", "serverAddr", "原样往返：`session-terminals` 的终端原样交回 `terminal-processes`（dial/terminal_processes.rs）"),
    ("SshConnection", "serverPort", "原样往返：`session-terminals` 的终端原样交回 `terminal-processes`（dial/terminal_processes.rs）"),
    ("DialRequest", "agent_sock", "拨号层：ssh-dial 认 ssh-agent 套接字（comms/ssh-dial/connect.rs）"),
    ("CaptureOpts", "abort_marker", "拨号层：ssh-dial 见到就收工（comms/ssh-dial/uses.rs）"),
    ("DeleteExpect", "empty_dir", "后端自己交：common/door.rs 删空目录走同一条入参，没有客户端交它"),
    ("MachineInterruptsReply", "relayedSessions", "对端后端：重启 / 退出那一问本机后端问到各台、加起来，再照它排两行（faces/sessions/record/read_face.rs::interrupts_hub · rows_of）"),
    ("MachineInterruptsReply", "relayedMaybe", "对端后端：同上（faces/sessions/record/read_face.rs::interrupts_hub · rows_of）"),
    ("MachineInterruptsReply", "liveStreams", "对端后端：同上（faces/sessions/record/read_face.rs::interrupts_hub · rows_of）"),
    ("SessionCommands", "skillsSlash", "对端后端：`compose-hint` 问会话所在那台的 `session-commands`，照这一格列不列 Skill（faces/sessions/compose_hint_face.rs::hint_of）"),
    ("SessionCommands", "shellPrefix", "对端后端：`compose-hint` 问会话所在那台的 `session-commands`，照这一格判输入框的 shell 模式（faces/sessions/compose_hint_face.rs::mode_of）"),
    ("AskReq", "asker", "后端自己交：答题钩子经环境来的那一发带发问进程 pid（control/sessions/asks/hook.rs::request），常驻照它认是不是 ccm 起的会话（control/sessions/asks/mod.rs · hook.rs::vouched）；没有客户端交它"),
];

/// 没有读者、还没裁的格：`(类型, 格, 为什么裁不了)`。裁一格删一条；两向相等。
const UNCUT: &[(&str, &str, &str)] = &[
    ("ChoresMarks", "startSkipped","盘上那一份原样作 `chores-mark` 回包：回包要另成一形"),
    ("QuotaWindow", "warnedAt", "额度账盘上那一形原样作 `quota-probe` 回包：回包要另成一形"),
    ("BrowseReply", "watch_failed", "该删；守它的 tests/backend/files/browse_watch_tests.rs 要连带改（另排）"),
    ("BrowseReply", "watch_error", "该删；守它的 tests/backend/files/browse_watch_tests.rs 要连带改（另排）"),
    ("ScannedAccount", "authReady", "后端自己用、该不出帧；界面那几份账号判据（accounts · account-chip · account-color · account-commands · judgment-single-home · account-availability-guard）的夹具与 eslint 守则都写着它，要连带改（另排）"),
    ("AccountRow", "authReady", "同 `ScannedAccount.authReady`"),
    ("AccountChange", "applied", "后端自己用、该不出帧；账号那几族判据（accounts_face · mcp_share_exec · trust_share_exec）经回包读它看行为，要先改成直接测本体"),
    ("VerifyReport", "checks", "同 `AccountChange.applied`：核对那几条判据经回包读逐项"),
    ("VerifyReport", "fails", "同 `VerifyReport.checks`"),
    ("TerminalPreviewReq", "scrollback", "终端往回看整条没有调用方，牵到托管终端那一侧（host/managed 要连带改（另排））"),
    ("Preview", "capped", "同 `TerminalPreviewReq.scrollback`：往回看那一截的回包"),
    ("Preview", "scrollback_lines", "同 `TerminalPreviewReq.scrollback`：往回看那一截的回包"),
    ("AliasBlockState", "conflictingFunctions", "后端自己用（`aliases-read` 拼 `clash` 那一句 · 足迹的冲突那几件）、该不出帧：块状态那一形与读回口共用，要另成后端私有一形（另排）"),
    ("ListMeta", "manifestPath", "没有读者（后端只写、不读回）；手机那几份账号夹具带着它，删要连带改（另排）"),
];

/// 去掉注释：`//` 到行尾 · `/* … */`；字符串原样留着（注释的记号在字符串里不算）。
fn strip_comments(s: &str) -> String {
    let b: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == '"' || c == '`' {
            let end = string_end(&b, i).unwrap_or(i);
            out.extend(&b[i..=end]);
            i = end + 1;
        } else if c == '/' && b.get(i + 1) == Some(&'/') {
            while i < b.len() && b[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && b.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < b.len() && !(b[i] == '*' && b[i + 1] == '/') {
                i += 1;
            }
            i += 2;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// 从 `at` 那个引号起，同一种引号收尾的位置（`"` `'` 不跨行，`` ` `` 跨行）；收不了尾 ⇒ `None`。
fn string_end(b: &[char], at: usize) -> Option<usize> {
    let q = b[at];
    let mut i = at + 1;
    while i < b.len() {
        match b[i] {
            '\\' => i += 1,
            '\n' if q != '`' => return None,
            c if c == q => return Some(i),
            _ => {}
        }
        i += 1;
    }
    None
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// 一份读者源码里以取格的写法出现的名字：`.名` · `::名` · `{名,` · `,名}` · `{名:` · `,名:` · `(名:` · `(名=` · `,名=` · 整串 `"名"`。
fn cell_reads(src: &str) -> std::collections::BTreeSet<String> {
    let b: Vec<char> = strip_comments(src).chars().collect();
    let mut code: Vec<char> = Vec::with_capacity(b.len());
    let mut got = std::collections::BTreeSet::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == '"' || c == '\'' {
            if let Some(end) = string_end(&b, i) {
                let inner: String = b[i + 1..end].iter().collect();
                if !inner.is_empty() && inner.chars().all(is_word) {
                    got.insert(inner);
                }
                code.extend(std::iter::repeat_n(' ', end + 1 - i));
                i = end + 1;
                continue;
            }
        }
        code.push(c);
        i += 1;
    }
    let prev = |at: usize| {
        code[..at]
            .iter()
            .rev()
            .find(|c| !c.is_whitespace())
            .copied()
    };
    let prev2 = |at: usize| {
        let mut it = code[..at].iter().rev().filter(|c| !c.is_whitespace());
        (it.next().copied(), it.next().copied())
    };
    let mut i = 0;
    while i < code.len() {
        if !is_word(code[i]) || (i > 0 && is_word(code[i - 1])) {
            i += 1;
            continue;
        }
        let start = i;
        while i < code.len() && is_word(code[i]) {
            i += 1;
        }
        let name: String = code[start..i].iter().collect();
        let rest: String = code[i..code.len().min(i + 8)]
            .iter()
            .filter(|c| !c.is_whitespace())
            .collect();
        let before = prev(start);
        let member = before == Some('.') || prev2(start) == (Some(':'), Some(':'));
        let keyed = matches!(before, Some('{' | ',' | '('))
            && (rest.starts_with(':') && !rest.starts_with("::") || rest.starts_with("?:"));
        let short =
            matches!(before, Some('{' | ',')) && (rest.starts_with(',') || rest.starts_with('}'));
        let named_arg = matches!(before, Some('(' | ','))
            && rest.starts_with('=')
            && !rest.starts_with("==")
            && !rest.starts_with("=>");
        if member || keyed || short || named_arg {
            got.insert(name);
        }
    }
    got
}

/// `dir` 底下扩展名在 `exts` 里的那几份（`exts` 为空 ⇒ 没有扩展名的那几份）的正文；生成物 · 测试不算。
fn walk(dir: &std::path::Path, exts: &[&str]) -> Vec<String> {
    guard_core::scan_tree!(dir, exts)
        .into_iter()
        .filter(|(p, _)| {
            let rel = p.strip_prefix(dir).unwrap_or(p);
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let wanted = if exts.is_empty() {
                !name.contains('.')
            } else {
                exts.iter().any(|x| name.ends_with(&format!(".{x}")))
            };
            let parts: Vec<&str> = name.split('.').collect();
            let test_file = parts.contains(&"test")
                || parts.first().and_then(|s| s.rsplit('_').next()) == Some("tests");
            wanted
                && !test_file
                && !rel
                    .components()
                    .any(|c| SKIP_DIRS.contains(&c.as_os_str().to_string_lossy().as_ref()))
        })
        .map(|(_, src)| src)
        .collect()
}

/// 生成的 TS 声明里一个类型的各格（对象键，连内联的）：`名:` · `名?:` · `"名":`。
fn cells_of_decl(src: &str) -> std::collections::BTreeSet<String> {
    let b: Vec<char> = strip_comments(src).chars().collect();
    let mut got = std::collections::BTreeSet::new();
    let mut i = 0;
    while i < b.len() {
        let (name, end) = if b[i] == '"' {
            match string_end(&b, i) {
                Some(e) => (b[i + 1..e].iter().collect::<String>(), e + 1),
                None => {
                    i += 1;
                    continue;
                }
            }
        } else if is_word(b[i]) && (i == 0 || !is_word(b[i - 1])) {
            let mut e = i;
            while e < b.len() && is_word(b[e]) {
                e += 1;
            }
            (b[i..e].iter().collect::<String>(), e)
        } else {
            i += 1;
            continue;
        };
        let mut j = end;
        if b.get(j) == Some(&'?') {
            j += 1;
        }
        if b.get(j) == Some(&':') && b.get(j + 1) != Some(&':') {
            got.insert(name);
        }
        i = end;
    }
    got
}

fn snake(n: &str) -> String {
    let mut s = String::new();
    for (k, c) in n.chars().enumerate() {
        if c.is_uppercase() && k > 0 {
            s.push('_');
        }
        s.extend(c.to_lowercase());
    }
    s
}

fn camel(n: &str) -> String {
    let mut s = String::new();
    let mut up = false;
    for c in n.chars() {
        if c == '_' {
            up = true;
        } else if up {
            s.extend(c.to_uppercase());
            up = false;
        } else {
            s.push(c);
        }
    }
    s
}

/// 线上每一格都有读者：生成的 TS 声明（`src/frontend/ui/generated/`，与线上 `serde_json` 同一套属性）里每个类型的每一格，
/// 在读者那几处（[`READERS`] · [`PROSE`]）以取格的写法出现过（名字按原样 · snake · camel 找），不然就得登在 [`ELSEWHERE`]（写谁读），
/// 或登在 [`UNCUT`]（没有读者、还裁不了，写为什么、要连带改什么）。后端自己还要用、两端不读的格住后端私有行（[`cmd_wire_carries_no_cell_kept_off_the_wire`]）。
/// 两向相等：表里的那一格得真在线上、真找不到读者。
/// 判法宽的一侧：同名的别的格也算读者 —— 零命中的一定没读者，有命中的不担保。
#[test]
fn cells_no_reader_reads_are_off_the_wire() {
    let root = guard_core::addr::repo_root();
    let mut reads = std::collections::BTreeSet::new();
    for (dir, exts) in READERS {
        let files = walk(&root.join(dir), exts);
        assert!(
            !files.is_empty(),
            "`{dir}` 底下一份读者都没有 —— 本条在空转"
        );
        for s in files {
            reads.extend(cell_reads(&s));
        }
    }
    let mut prose = walk(&root.join(PROSE), &["md", "rhai", "sh", "tpl"]);
    prose.extend(walk(&root.join(PROSE), &[]));
    // 从代码生成的命令参考（`shared/ccm/<功能>.md`）逐格照抄线上类型，不算读者；SKILL.md 里夹着的生成段同理。
    prose.retain(|s| !s.starts_with("<!-- 生成物"));
    let prose: Vec<String> = prose.iter().map(|s| without_generated(s)).collect();
    assert!(
        !prose.is_empty(),
        "`{PROSE}` 底下一份说明都没有 —— 本条在空转"
    );
    for s in prose {
        reads.extend(
            s.split(|c: char| !is_word(c))
                .filter(|w| !w.is_empty())
                .map(str::to_string),
        );
    }
    let gen = root.join("src/frontend/ui/generated");
    let mut unread = std::collections::BTreeSet::new();
    let mut cells = 0;
    for (path, src) in guard_core::scan_tree!(&gen, &["ts"]) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let Some(ty) = name.strip_suffix(".ts") else {
            continue;
        };
        // 只数线上类型（ts-rs 导出的那几份）：别的生成物是常量表（形色表 · 判据表 …），键不是线上的格。
        let ts_rs = src.lines().next() == Some(TS_RS_HEAD);
        if ty == "TypedCommands" || !ts_rs {
            continue;
        }
        for cell in cells_of_decl(&src) {
            cells += 1;
            if ![cell.clone(), snake(&cell), camel(&cell)]
                .iter()
                .any(|n| reads.contains(n))
            {
                unread.insert(format!("{ty}.{cell}"));
            }
        }
    }
    assert!(cells > 1000, "generated/ 里只认出 {cells} 格 —— 本条在空转");
    let listed: std::collections::BTreeSet<String> = ELSEWHERE
        .iter()
        .chain(UNCUT)
        .map(|(t, c, _)| format!("{t}.{c}"))
        .collect();
    let off: Vec<&String> = unread.difference(&listed).collect();
    let stale: Vec<&String> = listed.difference(&unread).collect();
    assert!(
        off.is_empty() && stale.is_empty(),
        "线上没有读者的格（删，或后端自己用的挪进后端私有行；读者真在别处 ⇒ 登 ELSEWHERE 写谁读）：{off:?}\n\
         ELSEWHERE · UNCUT 里已不在线上、或在读者那几处读得到的：{stale:?}"
    );
}

/// 说明里夹着的生成段（照线上类型 · 登记表现打的命令卡片 · 命令说明 · 功能地图 · 信封与协议级码）：`(开头, 收尾)`。
const GENERATED_SPANS: &[(&str, &str)] = &[
    ("<!-- 命令卡片", "<!-- /命令卡片 -->"),
    ("<!-- 命令：", "<!-- /命令 -->"),
    ("<!-- 功能地图", "<!-- /功能地图 -->"),
    ("<!-- 信封与协议级码", "<!-- /信封与协议级码 -->"),
];

/// 剥掉 [`GENERATED_SPANS`] 那几种生成段（连开头收尾两行）；没收尾的那一段原样留着（判法宽的一侧：多留只会多算读者）。
fn without_generated(s: &str) -> String {
    let mut out = s.to_string();
    for (open, close) in GENERATED_SPANS {
        let mut kept = String::with_capacity(out.len());
        let mut rest = out.as_str();
        while let Some(a) = rest.find(open) {
            let Some(b) = rest[a..].find(close) else {
                break;
            };
            kept.push_str(&rest[..a]);
            rest = &rest[a + b + close.len()..];
        }
        kept.push_str(rest);
        out = kept;
    }
    out
}

/// 生成段剥得干净、只剥生成段：段里照抄的格不留，段外手写的留着，没收尾的不剥。
#[test]
fn generated_sections_are_stripped_from_the_prose() {
    let s = "手写 kept_a\n<!-- 命令卡片（生成物）-->\n`{ empty_dir: true }`\n<!-- /命令卡片 -->\n\
             中间 kept_b\n<!-- 命令：x（生成物）-->\nscrollback?: number\n<!-- /命令 -->\n末尾 kept_c\n\
             <!-- 命令：没收尾 -->\nleft_open";
    let got = without_generated(s);
    for w in ["kept_a", "kept_b", "kept_c", "left_open"] {
        assert!(got.contains(w), "段外的 `{w}` 被剥了：{got}");
    }
    for w in ["empty_dir", "scrollback"] {
        assert!(!got.contains(w), "生成段里的 `{w}` 没剥：{got}");
    }
}

/// 判法自己的正控：取格的写法认得出，注释 · 带别的字的字符串 · 声明里的名字不算。
#[test]
fn a_cell_read_is_told_from_a_mention() {
    let got = cell_reads(
        "const reading = t(\"kit.state.reading\"); // x.gone\n\
         a.seen; f(b?.deep); { short, other }; g({ key: 1 }); h(named = 2); m[\"quoted\"];",
    );
    let want: std::collections::BTreeSet<String> =
        ["seen", "deep", "short", "other", "key", "named", "quoted"]
            .iter()
            .map(|s| s.to_string())
            .collect();
    assert_eq!(got, want);
    let decl =
        cells_of_decl("export type X = { a: string, \"b\"?: number, c: { d: Y }, e: A::B };");
    assert_eq!(
        decl,
        ["a", "b", "c", "d", "e"]
            .iter()
            .map(|s| s.to_string())
            .collect()
    );
}

/// cmd-wire 里还没挪回后端的不上线格：`(文件, 类型.格, 卡在哪)`。挪一格删一条；两向相等。
/// 卡着的是别的块此刻占着的后端文件（造它或读它的那几处），放开了照「后端私有行 ＋ 出口那一下再造线上类型」挪。
const SKIP_LEFT: &[(&str, &str, &str)] = &[];

/// 不进 JSON、却照样过线的格：跟在那一行后面的原样体（行协议 `resident_client::line`，`<n> <JSON>\n<体>`）。`(文件, 类型.格, 为什么)`；两向相等。
const ON_THE_BODY: &[(&str, &str, &str)] = &[
    (
        "frame.rs",
        "Reply.body",
        "应答那一行后面跟着的原样体，读写两头装进 · 拿出",
    ),
    (
        "mod.rs",
        "ReadChunkReply.content",
        "读回的那一块是应答后面跟着的原样体（`Carries`）",
    ),
    (
        "mod.rs",
        "FilesStageChunkReq.content",
        "送的那一块是命令后面跟着的原样体（`Carries`）",
    ),
    (
        "mod.rs",
        "FilesTextPartReq.content",
        "存大文本的那一段是命令后面跟着的原样体（`Carries`）",
    ),
    (
        "mod.rs",
        "FilesPullPartReply.content",
        "拉回的那一段是应答后面跟着的原样体（`Carries`）",
    ),
];

/// 一份 Rust 源里不上线的格落在哪：`类型.格`（枚举里的 ⇒ `枚举::变体.格`）。
/// 不上线 ＝ 那一格的属性（可跨行，连 `cfg_attr(…, serde(…))` 里的）里某个 `serde(…)` 有 `skip` · `skip_serializing`，
/// 或 `skip_serializing_if` 指着恒真的判法（`always` 里的名字：生产段里函数体只有 `true` 的那几个，[`always_true_fns`]）。
/// 只看生产段（[`guard_core::production_code`]：测试段与注释都去掉）。
fn skipped_cells(src: &str, always: &std::collections::BTreeSet<String>) -> Vec<String> {
    let prod = guard_core::production_code(src);
    let name_after = |l: &str, kw: &str| {
        l.split_once(kw).map(|(_, r)| {
            r.chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect::<String>()
        })
    };
    // 一整条属性（可跨行）里每个 `serde(…)`（连 `cfg_attr(…, serde(…))` 里的）的各项，任一项说不序列化 ⇒ 不上线。
    let kept_off = |attr: &str| {
        attr.match_indices("serde(").any(|(at, _)| {
            let mut depth = 0usize;
            let mut items = vec![String::new()];
            for c in attr[at + "serde(".len()..].chars() {
                match c {
                    '(' => depth += 1,
                    ')' if depth == 0 => break,
                    ')' => depth -= 1,
                    ',' if depth == 0 => {
                        items.push(String::new());
                        continue;
                    }
                    _ => {}
                }
                items.last_mut().unwrap().push(c);
            }
            items.iter().map(|s| s.trim()).any(|item| match item {
                "skip" | "skip_serializing" => true,
                _ => item
                    .strip_prefix("skip_serializing_if")
                    .and_then(|r| r.trim_start().strip_prefix('='))
                    .map(|r| r.trim().trim_matches('"'))
                    .is_some_and(|p| always.contains(p.rsplit("::").next().unwrap_or(p))),
            })
        })
    };
    let (mut ty, mut variant, mut is_enum) = (String::new(), None::<String>, false);
    let mut pending = false;
    // 读到一半的属性（`#[` 起、方括号还没合上）。
    let mut attr: Option<String> = None;
    let mut out = Vec::new();
    for line in prod.lines() {
        let t = line.trim();
        let indent = line.len() - line.trim_start().len();
        if attr.is_some() || t.starts_with("#[") {
            let a = attr.get_or_insert_with(String::new);
            a.push_str(t);
            a.push(' ');
            if a.matches('[').count() == a.matches(']').count() {
                pending |= kept_off(a);
                attr = None;
            }
            continue;
        }
        if let Some(n) = name_after(line, "pub struct ") {
            (ty, variant, is_enum) = (n, None, false);
        } else if let Some(n) = name_after(line, "pub enum ") {
            (ty, variant, is_enum) = (n, None, true);
        } else if is_enum && indent == 4 {
            let n: String = t.chars().take_while(|c| c.is_alphanumeric()).collect();
            if !n.is_empty() && t[n.len()..].trim_start().starts_with('{') {
                variant = Some(n);
            }
        }
        if pending && !t.is_empty() && t.chars().next() != Some('#') {
            pending = false;
            let field: String = t
                .trim_start_matches("pub(crate) ")
                .trim_start_matches("pub ")
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            out.push(match &variant {
                Some(v) => format!("{ty}::{v}.{field}"),
                None => format!("{ty}.{field}"),
            });
        }
    }
    assert!(
        attr.is_none(),
        "有一条属性的方括号到文件末尾都没合上（字串里落单的 `[` `]`？）—— 判法把后面整段当属性吞了：{attr:?}"
    );
    out
}

/// 一份 Rust 源的生产段里函数体只有 `true` 的函数名（拿来当 `skip_serializing_if` ⇒ 那一格永不上线）。
fn always_true_fns(src: &str) -> Vec<String> {
    let prod = guard_core::production_code(src);
    let mut out = Vec::new();
    let mut rest = prod.as_str();
    while let Some(at) = rest.find("fn ") {
        let after = &rest[at + 3..];
        rest = after;
        let name: String = after
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        let Some(open) = after.find('{') else { break };
        let Some(close) = after[open..].find('}') else {
            break;
        };
        if !name.is_empty() && after[open + 1..open + close].trim() == "true" {
            out.push(name);
        }
    }
    out
}

/// cmd-wire 生产段零不上线的格（`skip` · `skip_serializing` · 恒真的 `skip_serializing_if`）：契约包里只放线上类型，
/// 后端自己用的格住后端私有行、出口那一下再造线上类型（没挪完的登在 [`SKIP_LEFT`]，写卡在哪；两向相等）。
#[test]
fn cmd_wire_carries_no_cell_kept_off_the_wire() {
    let root = guard_core::addr::repo_root();
    let mut found = std::collections::BTreeSet::new();
    let mut files = 0;
    let srcs = guard_core::scan_tree!(&root.join("src/common/cmd-wire/src"), &["rs"]);
    let always: std::collections::BTreeSet<String> = srcs
        .iter()
        .flat_map(|(_, src)| always_true_fns(src))
        .collect();
    for (path, src) in &srcs {
        files += 1;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        for c in skipped_cells(src, &always) {
            found.insert(format!("{name} {c}"));
        }
    }
    assert!(files > 20, "cmd-wire 底下只认出 {files} 份 —— 本条在空转");
    let listed: std::collections::BTreeSet<String> = SKIP_LEFT
        .iter()
        .chain(ON_THE_BODY)
        .map(|(f, c, _)| format!("{f} {c}"))
        .collect();
    let off: Vec<&String> = found.difference(&listed).collect();
    let stale: Vec<&String> = listed.difference(&found).collect();
    assert!(
        off.is_empty() && stale.is_empty(),
        "cmd-wire 里不上线的格（挪进后端私有行，出口那一下再造线上类型）：{off:?}\n\
         SKIP_LEFT 里已经挪走的：{stale:?}"
    );
}

/// 判法自己的正控：结构体的格 · 枚举变体的格认得出；注释里的 `serde(skip)`、测试段里的不算。
#[test]
fn a_kept_off_cell_is_found_by_its_type() {
    let src = "//! 写着 `#[serde(skip)]` 的注释\n\
        pub struct A {\n    pub x: u32,\n    /// 说明\n    #[serde(skip)]\n    #[cfg_attr(test, ts(skip))]\n    pub y: u32,\n}\n\
        pub enum B {\n    Plain,\n    V {\n        #[serde(skip)]\n        z: String,\n    },\n}\n\
        #[cfg(test)]\nmod t {\n    struct C {\n        #[serde(skip)]\n        w: u8,\n    }\n}\n";
    assert_eq!(
        skipped_cells(src, &Default::default()),
        vec!["A.y".to_string(), "B::V.z".to_string()]
    );
}

/// 判法自己的正控：`skip_serializing`（连在别的项后面）· 恒真的 `skip_serializing_if` 也认作不上线，
/// 写成多行的 · 包在 `cfg_attr(…, serde(…))` 里的同样认；只跳反序列化的 · 判法不恒真的 `skip_serializing_if` 照常上线，不算。
#[test]
fn a_cell_never_serialized_is_found_in_every_form() {
    let src = "fn never(_: &u8) -> bool {\n    true\n}\nfn is_off(b: &bool) -> bool {\n    !*b\n}\n\
        pub struct A {\n    #[serde(default, skip_serializing)]\n    pub x: u8,\n\
        \x20   #[serde(skip_serializing_if = \"crate::never\")]\n    pub y: u8,\n\
        \x20   #[serde(skip_deserializing)]\n    pub z: u8,\n\
        \x20   #[serde(default, skip_serializing_if = \"is_off\")]\n    pub w: bool,\n\
        \x20   #[serde(default, skip_serializing_if = \"Option::is_none\")]\n    pub v: Option<u8>,\n\
        \x20   #[serde(\n        default,\n        skip_serializing\n    )]\n    pub m: u8,\n\
        \x20   #[cfg_attr(feature = \"x\", serde(skip_serializing))]\n    pub c: u8,\n\
        \x20   #[cfg_attr(feature = \"x\", ts(skip))]\n    pub t: u8,\n}\n";
    let always = always_true_fns(src).into_iter().collect();
    assert_eq!(
        skipped_cells(src, &always),
        ["A.x", "A.y", "A.m", "A.c"]
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>()
    );
}

/// 失败只一种值（`Said`）：经 `Said::new` 带码，投出去那一下码缺 ⇒ 兜底码。
#[test]
fn a_failure_settles_with_its_code_or_the_fallback() {
    use crate::common::said::Said;
    use crate::wire::spec::Settle as _;
    assert_eq!(
        crate::common::said::Said::new("bad_args", "x".to_string())
            .settle("cmd")
            .code,
        "bad_args"
    );
    assert_eq!(Said::from("y").settle("cmd").code, "failed");
}
