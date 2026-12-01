//! 格目录的判据：目录 ＝ 成品真序列化出来的格（两向）。
//!
//! 整份目录（`catalog`）· 冻结格（`FROZEN`）住 `cells_catalog_support.rs`（`test_support`，主 crate 的 `build_id_guard` 也读）。
//! 成品的全集在登记处（各功能 `Feature.products`）⇒ 本判据挂在主 crate（`cross/faces.rs`）。

use crate::faces::cells_catalog::test_support::{catalog, frozen_of, Frozen, FROZEN};
use crate::faces::cells_catalog::*;
use crate::wire::SessionFaceExt as _;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

use crate::stream::inbound::registry::FEATURES;
use crate::stream::inbound::views::products_in;

fn products() -> impl Iterator<Item = &'static Product> + Clone {
    products_in(FEATURES)
}

/// 登进格目录的成品名的全集（各功能 `Feature.products` 并起来）：多一件 · 少一件都要在这里改，金样跟着重打。
#[test]
fn the_registered_products_are_exactly_these() {
    let mut got: Vec<&str> = products().map(|p| p.name).collect();
    got.sort_unstable();
    let mut want = vec![
        "record",
        "facts",
        "needs_row",
        "index_row",
        "read_row",
        "session_added",
        "session_status",
        "session_left",
        "history_list",
        "groups_read",
        "quota_read",
        "rotation_view",
        "files_ls",
        "ext_list",
        "terminals_list",
        "data_report",
    ];
    want.sort_unstable();
    assert_eq!(got, want);
}

fn product(name: &str) -> &'static Product {
    products()
        .find(|p| p.name == name)
        .unwrap_or_else(|| panic!("目录里没有成品 {name}"))
}

fn catalog_of(name: &str) -> BTreeMap<String, Cell> {
    cells_of(product(name))
        .0
        .into_iter()
        .map(|c| (c.path.clone(), c))
        .collect()
}

/// 一份真成品（JSON）里出现的格路径：写法与目录同一种；以 id 为键的表 · 透传的一团 · 判别格按目录认。
/// 值是 `null` 的格算「出现了」（线上那一格在，只是这一次没有值）。
fn seen(
    v: &Value,
    path: &str,
    tags: &[(&str, &str)],
    cat: &BTreeMap<String, Cell>,
    out: &mut BTreeMap<String, Vec<String>>,
) {
    match v {
        // 可缺的一整块（结构体那一格是 `null`）：这一次没有，它底下的格在别的成品里见。
        Value::Null
            if !cat.contains_key(path)
                && cat.keys().any(|k| k.starts_with(&format!("{path}."))) => {}
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {
            let at = out.entry(path.to_string()).or_default();
            if let Value::String(s) = v {
                at.push(s.clone());
            }
        }
        Value::Array(items) => {
            let at = format!("{path}[]");
            // 空列表：那一格在线上（只是这一次没有项）—— 只在它本身是叶子格（值的列表）时算出现。
            if items.is_empty() && cat.contains_key(&at) {
                out.entry(at.clone()).or_default();
            }
            for it in items {
                seen(it, &at, tags, cat, out);
            }
        }
        Value::Object(m) => {
            if cat.get(path).is_some_and(|c| c.ty == "object") {
                out.entry(path.to_string()).or_default();
                return;
            }
            let star = join(path, "*");
            if cat.keys().any(|k| {
                k == &star
                    || k.starts_with(&format!("{star}."))
                    || k.starts_with(&format!("{star}["))
            }) {
                for x in m.values() {
                    seen(x, &star, tags, cat, out);
                }
                return;
            }
            let disc = m.iter().find_map(|(k, x)| match x {
                Value::String(s) if is_tag(tags, path, k) => Some((k.as_str(), s.as_str())),
                _ => None,
            });
            let base = disc.map_or_else(|| path.to_string(), |(k, s)| picked(path, k, s));
            for (k, x) in m {
                if disc.is_some_and(|(dk, _)| dk == k) {
                    out.entry(join(path, k)).or_default();
                } else {
                    seen(x, &join(&base, k), tags, cat, out);
                }
            }
        }
    }
}

fn seen_all(name: &str, vals: &[Value]) -> BTreeSet<String> {
    seen_values(name, vals).into_keys().collect()
}

/// 同 [`seen_all`]，每条路径带上它在这几份里出现过的字符串值。
fn seen_values(name: &str, vals: &[Value]) -> BTreeMap<String, Vec<String>> {
    let p = product(name);
    let cat = catalog_of(name);
    let mut out = BTreeMap::new();
    for v in vals {
        seen(v, "", p.tags, &cat, &mut out);
    }
    out
}

/// 一条真路径能读成的全部写法（去掉任意几处挑法）：目录把每一种都有的格提到挑法外面写，真路径要能对上它。
fn gens(p: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::from([p.to_string()]);
    let mut todo = vec![p.to_string()];
    while let Some(x) = todo.pop() {
        for (pre, list, _, _, rest) in picks(&x) {
            let g = unpicked(&pre, list, &rest);
            if out.insert(g.clone()) {
                todo.push(g);
            }
        }
    }
    out
}

fn golden(file: &str) -> String {
    let path = guard_core::addr::repo_root()
        .join("tests/__fixtures__")
        .join(file);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("读不了 {}: {e}", path.display()))
}

/// 各件成品的真样子：跨语言金样里由真代码写出来的那几份（＋ 金样里恰好缺的那一格，用真代码现造）。
/// 挂着的待答请求那一格用真路子现造：Claude 适配层读一份提问的 hook 输入（子 agent 发的、带说明的选项）⇒ 通用层写成品、配进 needs；
/// 另配一份没有挂着请求的（`manualText` 那一格）。
fn dressed_needs(base: Option<crate::observe::recognize::facts::Needs>) -> Vec<Value> {
    let hook = serde_json::json!({
        "session_id": "s", "hook_event_name": "PermissionRequest", "agent_id": "a", "agent_type": "t",
        "tool_name": "AskUserQuestion",
        "tool_input": {"questions": [{"question": "q", "header": "h", "multiSelect": false,
            "options": [{"label": "l", "description": "d"}]}]}
    });
    let asked = crate::agents::claudecode::asks::read(&hook).unwrap();
    let ask = crate::agents::asks::Asked {
        ask: crate::agents::asks::product_of("ask-1", &asked, true, None, None),
        since_ms: 1,
    };
    // 挡着终端的那一条（上面那份，带 agent_id）界面答不了、不交 `ask`；再配一条答得了的替身请求，`ask` 那几格才在真成品里出现。
    let answerable = crate::agents::asks::Asked {
        ask: crate::agents::asks::specimen(),
        since_ms: 1,
    };
    [
        crate::observe::recognize::facts::dress_ask_with(base.clone(), Some(ask), 2),
        crate::observe::recognize::facts::dress_ask_with(base.clone(), Some(answerable), 2),
        crate::observe::recognize::facts::dress_ask_with(base, None, 2),
    ]
    .into_iter()
    .map(|n| serde_json::to_value(n).unwrap())
    .collect()
}

fn corpus(name: &str) -> Vec<Value> {
    let mut v = corpus_unstamped(name);
    // 会话三帧的发帧时刻只在写出那一下盖（`FrameExit::stamp_at`），会话流金样存的是盖之前那一形 ⇒
    // 照真路子盖一帧、取它脸上那一格，给每一帧配一份盖过的。
    if matches!(name, "session_added" | "session_status" | "session_left") {
        use crate::wire::FrameExit as _;
        let stamped = serde_json::to_value(
            <crate::wire::Frame as crate::wire::FrameMake>::session_left(
                "s".into(),
                crate::wire::Life::Gone,
                None,
                None,
            )
            .stamp_at(&crate::common::time::Tz::default(), 7),
        )
        .unwrap();
        let sent = stamped["face"]["sentAt"].clone();
        assert!(sent.is_number(), "盖过的那一帧脸上没有 sentAt：{stamped}");
        // 机器那一枚只在本机后端收下别台的会话三帧那一下盖（`Received::from_machine`）⇒ 同样照真路子盖一帧、取那一格。
        use crate::wire::stamp::Received as _;
        let received = serde_json::to_value(
            <crate::wire::Frame as crate::wire::FrameMake>::session_left(
                "s".into(),
                crate::wire::Life::Gone,
                None,
                None,
            )
            .from_machine("far"),
        )
        .unwrap();
        let machine = received["face"]["machine"].clone();
        assert!(
            machine.is_string(),
            "收下的那一帧脸上没有 machine：{received}"
        );
        // 收场那一格只经 `SessionFaceExt::ended` 那一口进活会话的脸（状态帧带；宣告那一帧同 `needs` 不带，离开那一帧不活了、不带）⇒ 照真路子带一张、取那一格。
        use crate::wire::SessionFaceExt as _;
        let ended =
            serde_json::to_value(crate::wire::SessionFace::of(crate::wire::Life::Gone).ended(
                Some(cmd_wire::sessions::asks::needs::AskEnd {
                    id: "i".into(),
                    said: crate::common::cells::Words("a".into()),
                    stays: true,
                }),
            ))
            .unwrap();
        let ask_end = ended["askEnd"].clone();
        assert!(ask_end.is_object(), "带过收场的脸上没有 askEnd：{ended}");
        let live = name == "session_status";
        let more: Vec<Value> = v
            .iter()
            .map(|f| {
                let mut f = f.clone();
                f["face"]["sentAt"] = sent.clone();
                f["face"]["machine"] = machine.clone();
                if live {
                    f["face"]["askEnd"] = ask_end.clone();
                }
                f
            })
            .collect();
        v.extend(more);
    }
    v
}

fn corpus_unstamped(name: &str) -> Vec<Value> {
    match name {
        // 两家各一份：Claude 那份按类造 · Codex 那份是一整份造的 rollout 走读页那一遍（同一件成品、同一份格目录）。
        "record" => ["record.golden.jsonl", "record-codex.golden.jsonl"]
            .iter()
            .flat_map(|f| golden(f).lines().map(str::to_string).collect::<Vec<_>>())
            .map(|l| serde_json::from_str::<Value>(&l).unwrap()["record"].clone())
            .collect(),
        "facts" => {
            let g: Value = serde_json::from_str(&golden("session-reads.golden.json")).unwrap();
            let mut f = g["history-facts"].clone();
            // 金样那份会话不在后台任务运行中那一态（`background` 是 null）⇒ 用真判定现造一份（一条没收场的后台命令；那份账不上线）。
            let tasks = vec![crate::observe::recognize::facts::BgTask {
                call: "tu-b1".into(),
                task: Some("bb1".into()),
                cmd: Some("make test-all".into()),
                at: Some("2026-10-09T08:00:00.000Z".into()),
            }];
            f["background"] = serde_json::to_value(
                crate::observe::recognize::facts::background_of(&tasks, None, u64::MAX / 2),
            )
            .unwrap();
            // 金样那份会话不是分叉来的（`forkedLine` 缺）⇒ 同上，用真函数现造那一句。
            f["forkedLine"] =
                serde_json::to_value(crate::observe::recognize::facts::forked_line("p")).unwrap();
            // 金样那份会话只有一个写入进程（`writersLine` 缺）⇒ 同上，用真判定现造两个进程的那一句。
            f["writersLine"] =
                serde_json::to_value(crate::observe::recognize::facts::writers_line(&[1, 2]))
                    .unwrap();
            // 金样那份会话没有血缘（`parent` 是 null、`children` 空）⇒ 同上，用真判定现造一份：
            // 主会话起它时写了 `--tab hide`、它起的子会话照偏好隐藏（两格都带隐藏那一格）。
            let mut here = crate::history::session_hidden::Here::default();
            for (kid, parent) in [("s-golden", "s-main"), ("s-kid", "s-golden")] {
                here.lineage.parents.insert(
                    kid.into(),
                    crate::history::lineage::Parent {
                        parent: parent.into(),
                        agent: "claude".into(),
                        at: 1,
                    },
                );
            }
            here.ledger.tabs.insert(
                "s-main".into(),
                crate::control::sessions::launch::launch_account::LaunchTab {
                    tab: cmd_wire::sessions::session::Tab::Hide,
                    alias: None,
                },
            );
            let (parent, children) = crate::faces::cells_catalog::test_support::kin_of(
                std::path::Path::new("/nonexistent-cells-catalog-home"),
                "s-golden",
                &here,
            );
            f["startedBy"] = serde_json::to_value(parent).unwrap();
            f["children"] = serde_json::to_value(children).unwrap();
            // 夹具里血缘那两条都不活 ⇒ 脸照活着在跑的那一形现造（活着那几格才露得出来）。
            let live = serde_json::to_value(
                crate::wire::SessionFace::of(crate::wire::Life::Live {
                    activity: Some(crate::agents::SessionActivity::Working),
                    host: None,
                })
                .housed_in(Some(&crate::wire::SessionContainer::Tmux {
                    terminal: Some("t".into()),
                })),
            )
            .unwrap();
            f["startedBy"]["face"] = live.clone();
            f["children"][0]["face"] = live;
            let mut out = vec![f.clone()];
            let mut off = f.clone();
            // 无人答时自动答那一格 · 上一条请求收场那一格（真跑要一条挂过的请求）：替人答过的那一句（留着）配一份，
            // 终端先答了的那一句（不留着）配一份。
            off["autoAnswer"] = serde_json::json!(10);
            off["askEnd"] = serde_json::json!({
                "id": "ask-1",
                "said": copy_core::copy_text(
                    "beAsk.auto.answered",
                    &[
                        ("dur", &copy_core::format_duration(600_000)),
                        ("say", &crate::control::sessions::asks::auto_say())
                    ]
                ),
                "stays": true,
            });
            out.push(off.clone());
            off["askEnd"] = serde_json::json!({
                "id": "ask-1",
                "said": copy_core::copy_text("askBlock.gone.elsewhere", &[]),
                "stays": false,
            });
            out.push(off);
            out
        }
        // 清单那一行用真判定现造（金样生成那一处不起进程，答不出非空的清单）。
        "needs_row" => {
            let pending = vec![crate::observe::recognize::facts::PendingCall {
                id: "c".into(),
                name: "Bash".into(),
                what: Some("ls".into()),
                at: None,
                at_ms: None,
                state: crate::observe::recognize::facts::StepWait::Running,
                why: None,
                text: None,
                why_text: None,
            }];
            let wait = crate::observe::recognize::facts::PidWait {
                waiting_for: Some(crate::agents::WaitOn::Permission),
                since_ms: Some(1),
                read_at_ms: 2,
            };
            let needs = crate::observe::recognize::facts::needs_of(
                Some(crate::agents::claudecode::AGENT_KIND),
                &pending,
                Some(&wait),
            )
            .unwrap();
            let mut rows = vec![
                serde_json::to_value(crate::observe::accounts_query::NeedsRow {
                    sid: "s".into(),
                    label: crate::common::cells::Words("t".into()),
                    needs: needs.clone(),
                    // 隐藏的会话照样在需手动清单里、带着那一格（真判定现造）。
                    hidden: crate::history::session_hidden::judge(
                        &crate::history::session_hidden::Facts {
                            bg: true,
                            rules: crate::history::session_hidden::Rules {
                                child_tab: cmd_wire::sessions::session::Tab::Hide,
                                bg_tab: cmd_wire::sessions::session::Tab::Hide,
                            },
                            ..Default::default()
                        },
                    ),
                })
                .unwrap(),
            ];
            for n in dressed_needs(Some(needs)) {
                rows.push(serde_json::json!({"sid": "s", "needs": n}));
            }
            rows
        }
        "index_row" => {
            // 逐行那一形只在 CLI 那一臂（帧面按列排，`index.rs::pack_index`）⇒ 用真函数逐行现算：
            // 用户说的话（摘要 · 时刻）· 带工具调用的回复 · 系统注入 · 子运行里带代码块与全宽字的一行。
            let mut rows: Vec<Value> = [
                r#"{"type":"user","uuid":"in-1","timestamp":"t1","message":{"role":"user","content":"alpha zqx beta"}}"#,
                r#"{"type":"assistant","uuid":"out-1","timestamp":"t1a","parentUuid":"in-1","message":{"role":"assistant","content":[{"type":"text","text":"gamma zqx"},{"type":"tool_use","name":"x","input":{}}]}}"#,
                r#"{"type":"user","uuid":"meta-1","timestamp":"t1aa","parentUuid":"out-1","isMeta":true,"message":{"role":"user","content":"meta"}}"#,
            ]
            .iter()
            .map(|l| {
                serde_json::to_value(crate::observe::recognize::index_row::test_support::index_row(crate::agents::claudecode::AGENT_KIND, l.as_bytes(), 0, l.len() as u64)).unwrap()
            })
            .collect();
            let line = r#"{"type":"assistant","uuid":"a-1","isSidechain":true,"agentId":"ag","message":{"content":[{"type":"text","text":"\u4e2d\n```\nx\n```"}]}}"#.as_bytes();
            rows.push(
                serde_json::to_value(
                    crate::observe::recognize::index_row::test_support::index_row(
                        crate::agents::claudecode::AGENT_KIND,
                        line,
                        0,
                        line.len() as u64,
                    ),
                )
                .unwrap(),
            );
            rows
        }
        // 行摘要：真走读核（Claude 那一家）读金样记录的原文，再加一行不进界面的（只有 `{end, hash}`）与一截残尾（`end` 是 null）。
        "read_row" => {
            let page = format!(
                "{}\n{}\n{{torn",
                r#"{"type":"user","uuid":"u1","timestamp":"2026-10-09T01:30:00.000Z","cwd":"/w","message":{"role":"user","content":"q"}}"#,
                r#"{"type":"permission-mode","permissionMode":"default","sessionId":"s"}"#,
            );
            let face = crate::agents::claudecode::RECORDS;
            let mut reader = crate::observe::query::body::Reader::new(&face, Default::default());
            crate::observe::query::body::rows_of(&mut reader, 0, page.as_bytes())
                .into_iter()
                // 插件附的那一格：此刻只有 translate 一家，状态照它真出格的那一口造。
                .map(|mut r| {
                    r.cells = vec![cmd_wire::sessions::record::cells::RecordCell::Translate(
                        vec![cmd_wire::translate::TranslateCell {
                            id: "u1".into(),
                            at: cmd_wire::translate::TranslateAt::Prose { b: 0, s: 0 },
                            state: crate::control::translate::failed::pending_state(),
                        }],
                    )];
                    r
                })
                .map(|r| serde_json::to_value(r).unwrap())
                .collect()
        }
        // 额度账：金样各案例的回包（真出口写的）＋ 金样里恰好没有的那几格用真判定现造一份
        // （照原名的各窗口 · 到线 · 别台的钟走在前面 · 账上记了各窗口几点看到 · 没出过数的订阅号的标识）。
        "quota_read" => {
            let g: Value = serde_json::from_str(&golden("quota-read.golden.json")).unwrap();
            let mut out: Vec<Value> = g["cases"]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| c["reply"].clone())
                .collect();
            out.push(serde_json::to_value(real_quota_read()).unwrap());
            out
        }
        "history_list" => {
            let mut g: Value = serde_json::from_str(&golden("history-list.golden.json")).unwrap();
            // 金样里没有「记录已不在」那一行（离开「活」两样都能换）⇒ 补一行，灰的那两格（`can.*.why`）才露得出来。
            let gone = serde_json::to_value(
                <crate::wire::SessionFace as crate::wire::SessionFaceExt>::of(
                    crate::wire::Life::Gone,
                ),
            )
            .unwrap();
            let up = g["up"].as_object_mut().unwrap();
            let mut r = up.values().next().unwrap().clone();
            r["face"] = gone;
            r["sessionId"] = Value::from("gone");
            up.insert("gone".into(), r.clone());
            // 金样那几行都出自不声明归档面的那一家（`archive` 是 null）⇒ 再补一行带归档那一格（真类型写出来），那三格才露得出来。
            let mut a = r;
            a["archive"] = serde_json::to_value(cmd_wire::sessions::history::listing::RowArchive {
                archived: false,
                label: cmd_wire::cells::Words("label-x".into()),
                failed: cmd_wire::cells::Words("failed-x".into()),
            })
            .unwrap();
            a["sessionId"] = Value::from("archivable");
            up.insert("archivable".into(), a);
            let order = g["order"].as_array_mut().unwrap();
            order.push(Value::from("gone"));
            order.push(Value::from("archivable"));
            vec![g]
        }
        // 组：没有跨语言金样 ⇒ 照本机后端那一步真合一份（`groups::merge`，纯函数）：答了的一台 · 上次所知的一台 · 读不到的一台 · 没同步过的一台，
        // 名字三种来处（答了的那片 · 上次那片 · 哪片都没有记录）都出。
        "groups_read" => vec![serde_json::to_value(real_groups_read()).unwrap()],
        // 会话流金样里没有「记录已不在」那一帧（离开「活」两样都能换）⇒ 补一帧，灰的那两格才露得出来。
        "session_left" => {
            let mut v: Vec<Value> = golden("session-stream.golden.jsonl")
                .lines()
                .map(|l| serde_json::from_str::<Value>(l).unwrap())
                .filter(|v| v["kind"] == "session_left")
                .collect();
            v.push(
                serde_json::to_value(
                    <crate::wire::Frame as crate::wire::FrameMake>::session_left(
                        "s".into(),
                        crate::wire::Life::Gone,
                        None,
                        None,
                    ),
                )
                .unwrap(),
            );
            v
        }
        // 会话流金样里那条会话不在等人（脸上没有 `needs`）⇒ 照真路子现造两帧：配好的那一份（`needs_of` → `dress_ask_with`，
        // 界面答得了 · 答不了各一）经状态一句那一口（`line_of` → `saying`）进脸。
        "session_status" => {
            use crate::observe::recognize::facts as f;
            use crate::wire::SessionFaceExt as _;
            let mut v: Vec<Value> = golden("session-stream.golden.jsonl")
                .lines()
                .map(|l| serde_json::from_str::<Value>(l).unwrap())
                .filter(|v| v["kind"] == "session_status")
                .collect();
            let pending = vec![f::PendingCall {
                id: "c".into(),
                name: "Bash".into(),
                what: Some("ls".into()),
                at: None,
                at_ms: None,
                state: f::StepWait::Running,
                why: None,
                text: None,
                why_text: None,
            }];
            let wait = f::PidWait {
                waiting_for: Some(crate::agents::WaitOn::Permission),
                since_ms: Some(1),
                read_at_ms: 0,
            };
            let facts = f::SessionFacts::default();
            for hung in [
                Some(crate::agents::asks::Asked {
                    ask: crate::agents::asks::specimen(),
                    since_ms: 0,
                }),
                None,
            ] {
                let needs = f::dress_ask_with(
                    f::needs_of(
                        Some(crate::agents::claudecode::AGENT_KIND),
                        &pending,
                        Some(&wait),
                    ),
                    hung,
                    1,
                );
                let a = crate::agents::SessionActivity::NeedsYou;
                let face = crate::wire::SessionFace::of(crate::wire::Life::Live {
                    activity: Some(a),
                    host: None,
                })
                .saying(f::line_of(Some(a), &facts, needs.as_ref()));
                let mut frame = v[0].clone();
                frame["face"] = serde_json::to_value(face).unwrap();
                v.push(frame);
            }
            v
        }
        "rotation_view" => vec![real_rotation_view()],
        "files_ls" => vec![real_files_ls()],
        "terminals_list" => vec![real_terminals_list()],
        "ext_list" => vec![real_ext_list()],
        "data_report" => real_data_report(),
        frame => golden("session-stream.golden.jsonl")
            .lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap())
            .filter(|v| v["kind"] == frame)
            .collect(),
    }
}

/// 照本机后端 `groups-read` 那一步真合的一份（[`corpus`] 用）：各台那一片照线上那一形造，机器名 · 标题是结构夹具。
fn real_groups_read() -> cmd_wire::sessions::groups::GroupsRead {
    use crate::wire::SessionFaceExt as _;
    use cmd_wire::sessions::groups::{
        GroupsHere, GroupsMachine, HereGroup, HereMember, MemberFacts,
    };
    use cmd_wire::sessions::history::listing::HistoryMachineRead as Read;
    use face_core::groups::{merge, Half};
    let m = cmd_wire::Machine::named;
    let member = |sid: &str, groups: &[&str], pinned: bool, life: crate::wire::Life| HereMember {
        sid: sid.into(),
        groups: groups.iter().map(|g| g.to_string()).collect(),
        pinned,
        face: crate::wire::SessionFace::of(life),
        facts: MemberFacts {
            title: crate::common::cells::Words(format!("t-{sid}")),
            cwd: Some(format!("/w/{sid}")),
            record: Some(format!("/r/{sid}.jsonl")),
            account: Some("work".into()),
            bg: false,
            at: Some(7),
        },
        // 栏上先后与起的时刻：一个组员带上（`bar[].rank` · `bar[].started` 才露得出来）。
        rank: (sid == "a").then(|| "V".into()),
        started: (sid == "a").then_some(5),
        bar: true,
    };
    let rec = |id: &str, name: &str| HereGroup {
        id: id.into(),
        name: name.into(),
        made: 3,
        named: 4,
        ..Default::default()
    };
    let live = |a| crate::wire::Life::Live {
        activity: Some(a),
        host: None,
    };
    // 每台那一片都带隐藏组（改名 · 解散那两格的 `why` 才露得出来）；b 在里面。
    // g3 嵌在 g1 底下（`parent` · 移到顶层那一格 `can.top` 才露得出来）。
    let here = GroupsHere {
        groups: vec![
            rec("g1", "front"),
            HereGroup {
                parent: Some("g1".into()),
                parented: 6,
                parent_rev: 1,
                ..rec("g3", "inner")
            },
            crate::history::groups::hidden_rec(),
        ],
        members: vec![
            member(
                "a",
                &["g1", "g9"],
                true,
                live(crate::agents::SessionActivity::NeedsYou),
            ),
            member(
                "b",
                &["g2", cmd_wire::sessions::groups::HIDDEN_GROUP],
                false,
                live(crate::agents::SessionActivity::Working),
            ),
        ],
    };
    let before = GroupsHere {
        groups: vec![rec("g2", "back")],
        members: vec![member("c", &["g2"], true, crate::wire::Life::Ended)],
    };
    let w = |s: &str| crate::common::cells::Words(s.into());
    merge(
        &[
            (m("c"), Half::Now(here)),
            (
                m("e"),
                Half::Before {
                    here: before,
                    at: w("1h"),
                    offline: w(&copy_core::offline("e")),
                },
            ),
            (m("f"), Half::None),
        ],
        vec![
            GroupsMachine {
                origin: m("c"),
                read: Read::Ok {
                    notice: Some("note".into()),
                },
            },
            GroupsMachine {
                origin: m("e"),
                read: Read::Stale {
                    why: "down".into(),
                    at: w("1h"),
                },
            },
            GroupsMachine {
                origin: m("f"),
                read: Read::Failed {
                    why: "unreadable".into(),
                },
            },
            GroupsMachine {
                origin: m("u"),
                read: Read::Unread,
            },
        ],
    )
}

/// 用真判定现造的一份 `quota-read`（[`corpus`] 里补金样没有的那几格）。
fn real_quota_read() -> cmd_wire::accounts::quota::QuotaRead {
    use crate::faces::accounts::quota::quota_read::{reply_of, Base, Seen, Unseen};
    use backend_accounts::quota::show;
    use backend_accounts::rotation::rules::decide::{WarmVerdict, WarmWhy};
    use cmd_wire::accounts::quota::UnseenHead;
    let now: u64 = 1_791_189_600;
    let agent = "claude-code";
    let o: backend_accounts::quota::ledger::Observed = serde_json::from_value(serde_json::json!({
        "agent": agent, "account": "a", "seenAt": now + 120,
        "reading": {"status": "warning", "refused": false, "limiting": "five_hour", "windows": [
            {"name": "five_hour", "used": 0.6, "resetsAt": now + 3600, "warnedAt": 0.5},
            {"name": "seven_day", "used": 0.2, "resetsAt": now - 10}
        ], "overage": {"status": "rejected", "resetsAt": now + 7200, "disabled": "org_level_disabled", "inUse": false}},
        "windowsSeen": {"five_hour": {"at": now + 120, "from": "headers"}},
        "perPct": {"five_hour": {"tokens": 25_000, "at": now + 120}}
    }))
    .unwrap();
    let slot = crate::agents::route_named(agent)
        .and_then(crate::agents::window_slot_of)
        .unwrap();
    let key = crate::agents::route_named(agent)
        .and_then(crate::agents::window_key_of)
        .unwrap();
    let facts = |kind| show::Facts {
        kind,
        login: show::LoginState::Ok,
        retry_at: None,
    };
    let mut sh = show::show(
        Some(&o),
        facts(backend_accounts::quota::facts::Kind::Sub),
        now,
        &slot,
    );
    sh.windows = show::windows_of(&o, &key, now);
    let u = show::show(
        None,
        facts(backend_accounts::quota::facts::Kind::Sub),
        now,
        &slot,
    );
    reply_of(
        Base {
            state: backend_accounts::quota::ledger::ReadState::Present,
            reason: None,
            detail: None,
            path: Some("/q".into()),
            now,
            usable: vec![(o.agent.clone(), "a".into())],
            earliest: None,
        },
        vec![Seen {
            agent: o.agent.clone(),
            account: o.account.clone(),
            seen_at: o.seen_at,
            reading: o.reading.clone(),
            show: sh,
            warm: WarmVerdict::Wait {
                until: Some(now + 3600),
                why: WarmWhy::Ticking,
            },
        }],
        vec![Unseen {
            head: UnseenHead {
                agent: crate::agents::AgentKind::new(agent),
                account: "b".into(),
                kind: u.kind,
                login: u.login,
                usage: u.usage.into(),
            },
            warm: WarmVerdict::Send(WarmWhy::NoWindow),
        }],
        &crate::common::time::TextClock::new(now, &crate::common::time::Tz::default()),
    )
}

/// 线上回包金样（`wire-replies.golden.json`）里那条命令由 Rust 照回包类型写出的那一份：结构夹具，每格都填，
/// 带数据的变体只取第一种（另几种由各 `real_*` 用真类型补）。
fn wire_reply(cmd: &str) -> Value {
    let g: Value = serde_json::from_str(&golden("wire-replies.golden.json")).unwrap();
    let rust = g["cases"][cmd]["rust"]
        .as_str()
        .unwrap_or_else(|| panic!("wire-replies 金样里没有 {cmd}"));
    serde_json::from_str(rust).unwrap()
}

fn push(list: &mut Value, item: Value) {
    list.as_array_mut().expect("不是列表").push(item);
}

/// `rotation-view`：线上回包金样那一份 ＋ 金样只取了第一种的那几处用真类型补齐
/// （提示的每一种 · 按钮「照编辑器重写」· 换号记录的每一种原因 · 自己一份的池子 · 带了 `limit` 才出的 `logPage`）。
fn real_rotation_view() -> Value {
    use cmd_wire::accounts::rotation::{
        RotHint, RotHintAct, RotHintDo, RotJoin, RotLogCause, RotLogPage, RotNote, RotOldFile,
        RotStrategyError,
    };
    fn to<T: serde::Serialize>(x: &T) -> Value {
        serde_json::to_value(x).unwrap()
    }
    let mut v = wire_reply("rotation-view");
    for hint in [
        RotHint::StrategyError {
            error: RotStrategyError {
                line: Some(3),
                msg: "m".into(),
            },
        },
        RotHint::TzUnknown { zone: "UTC".into() },
        RotHint::OldScripts {
            n: 1,
            files: vec![RotOldFile {
                name: "a.rhai".into(),
                path: "/s/a.rhai".into(),
            }],
        },
        RotHint::Newer,
        RotHint::Older { n: 2 },
        RotHint::WordsBad,
        RotHint::BookUnreadable { text: "b".into() },
    ] {
        push(
            &mut v["hints"],
            to(&RotNote {
                hint,
                tone: cmd_wire::cells::Tone::Warn,
                text: "t".into(),
                detail: None,
                acts: vec![RotHintAct {
                    does: RotHintDo::Rewrite,
                    label: "l".into(),
                    tip: None,
                }],
            }),
        );
    }
    let row = v["log"][0].clone();
    for cause in [
        RotLogCause::Unusable,
        RotLogCause::Temp,
        RotLogCause::UseNow,
        RotLogCause::Hold { until: Some(9) },
        RotLogCause::Error,
    ] {
        let mut r = row.clone();
        r["cause"] = to(&cause);
        push(&mut v["log"], r);
    }
    let mut own = v["join"]["choices"][0].clone();
    own["value"] = to(&RotJoin::Own("own-x".into()));
    push(&mut v["join"]["choices"], own);
    v["logPage"] = to(&RotLogPage {
        total: 9,
        exact: true,
        next: Some(2),
    });
    v
}

/// `files-ls`：线上回包金样那一份 ＋ 读不起来的那一行（三道门都是 `no`）· 续页那两格 · 采样时刻（金样那一份没问 `limit`）。
fn real_files_ls() -> Value {
    use cmd_wire::files::{Gate, Gates, PreviewGate};
    let mut v = wire_reply("files-ls");
    let mut e = v["up"]["k"].clone();
    e["gates"] = serde_json::to_value(Gates {
        preview: PreviewGate::No("n".into()),
        view: Some(Gate::No("n".into())),
        edit: Gate::No("n".into()),
    })
    .unwrap();
    e["hidden"] = Value::Bool(true);
    v["up"]["k2"] = e;
    push(&mut v["order"], Value::from("k2"));
    v["head"]["info"]["next"] = Value::from("k2");
    v["head"]["info"]["exact"] = Value::Bool(true);
    v["seen"] = serde_json::to_value(cmd_wire::cells::SeenAt {
        at_ms: 1,
        said: cmd_wire::cells::Words("s".into()),
    })
    .unwrap();
    v
}

/// `terminals-list`：线上回包金样那一份 ＋ 托管终端那一行（输入在别处 · 两样都做不了，各带码与那一句）。
fn real_terminals_list() -> Value {
    use cmd_wire::sessions::session::{Ability, InputHolder, Refused, TermInput, TerminalCan};
    let mut v = wire_reply("terminals-list");
    let mut t = v["terminals"][0].clone();
    t["input"] = serde_json::to_value(TermInput::Held {
        holder: InputHolder {
            mine: false,
            said: "s".into(),
        },
    })
    .unwrap();
    t["can"] = serde_json::to_value(TerminalCan {
        input: Ability::No {
            no: Refused::NotYours,
            said: "s".into(),
        },
        end: Ability::No {
            no: Refused::OtherWindows,
            said: "s".into(),
        },
    })
    .unwrap();
    push(&mut v["terminals"], t);
    v
}

/// `ext-list`：扩展页金样（`ext-flow.golden.json`）那一趟装卸里的表 ＋ 那一趟碰不到的几格用真类型补一行
/// （只在项目里的那一格 · 从项目装到全局 · 哪一家的 · 发布处 · 几种之一 · 没连上那台的那一句 · 那台的 MCP 那一团 · 一条问题）。
fn real_ext_list() -> Value {
    use crate::assets::ext::{
        ExtBring, ExtCell, ExtLoc, ExtPlace, ExtScope, ExtSource, ExtState, ExtTarget,
    };
    let g: Value = serde_json::from_str(&golden("ext-flow.golden.json")).unwrap();
    let mut v = g["list"].clone();
    let proj = || ExtLoc::Project { dir: "/p".into() };
    let cell = ExtCell {
        state: ExtState::Project,
        said: "s".into(),
        places: vec![ExtPlace {
            at: proj(),
            state: ExtState::Project,
            said: "s".into(),
            dir: Some("/p/.claude/skills/x".into()),
            uninstall: true,
            note: Some("n".into()),
            line: Some("l".into()),
        }],
        bring: Some(ExtBring {
            from: Some("laptop".into()),
            scope: ExtScope {
                from: proj(),
                to: ExtLoc::User,
            },
            targets: vec![ExtTarget {
                at: ExtLoc::User,
                ok: true,
                note: Some("n".into()),
            }],
        }),
        note: Some("n".into()),
    };
    let mut row = v["rows"][0].clone();
    push(&mut row["cells"], serde_json::to_value(cell).unwrap());
    row["agent"] = Value::from("claude-code");
    row["agentSaid"] = Value::from("Claude Code");
    row["variant"] = Value::from(1);
    row["picks"] = serde_json::json!([1, null]);
    row["heldSaid"] = Value::from("h");
    row["note"] = Value::from("n");
    row["source"] = serde_json::to_value(ExtSource {
        key: Some("laptop".into()),
        said: "s".into(),
    })
    .unwrap();
    push(&mut v["rows"], row);
    let mut m = v["machines"][0].clone();
    m["mcp"] = serde_json::json!({});
    m["offlineSaid"] = Value::from("o");
    push(&mut v["machines"], m);
    push(&mut v["problems"], Value::from("p"));
    v
}

/// `data-report`：足迹回包的钉样（`footprint-wire.pin.txt`，真出口写的）拼成整份：两种 tmux 形 · 家里那几样 · 待办的每一支；
/// 钉样碰不到的几格（改过的文件那几颗按钮 · 待办里跳去哪一页 · 怎么装的链接 · 刚做完 · 行差的降级那一句 · 文件大小）照线上形补。
fn real_data_report() -> Vec<Value> {
    let pin = golden("footprint-wire.pin.txt");
    let line = |k: &str| -> Value {
        let s = pin
            .lines()
            .find_map(|l| l.strip_prefix(&format!("{k}\t")))
            .unwrap_or_else(|| panic!("钉样里没有 {k}"));
        serde_json::from_str(s).unwrap()
    };
    let mut v = line("data-report.shape.tmux");
    v["own"] = line("data-report.own");
    for k in [
        "data-report.todo.every-branch",
        "data-report.todo.hooks-installed",
        "data-report.todo.same-file",
    ] {
        for c in line(k).as_array().unwrap() {
            push(&mut v["todo"], c.clone());
        }
    }
    v["changedFiles"][0]["acts"] = serde_json::json!([
        {"does": "revert", "label": "l", "ask": {"title": "t", "action": "a", "body": "b"}}
    ]);
    v["own"][0]["size_text"] = Value::from("1 KB");
    let todo = v["todo"].as_array_mut().unwrap();
    todo[0]["go"] = serde_json::json!({"page": "machine", "tab": "config", "anchor": "a"});
    todo[0]["howUrl"] = Value::from("https://example.invalid/how");
    todo[0]["newlyDone"] = Value::Bool(true);
    let with_diff = todo.iter_mut().find(|c| c["diff"].is_object()).unwrap();
    with_diff["diff"]["notice"] = Value::from("d");
    with_diff["diff"]["showAllText"] = Value::from("s");
    vec![v, line("data-report.shape.tmux-unknown")]
}

/// 类型里有、这件成品从不写的格：整份脸里的号只有会话那几帧带（宣告时判的），冷读出来的脸判不出。样本照实留空。
const NEVER_WRITTEN: &[(&str, &str)] = &[
    // `sync::Patch.seen` 只有 files-ls 填，历史清单从来不填。
    ("history_list", "seen"),
    ("facts", "startedBy.face.account"),
    ("facts", "children[].face.account"),
    // 机器那一枚只在本机后端收下别台的会话三帧那一下盖（`wire::stamp::Received::from_machine`）：回包里冷读的脸不带。
    ("facts", "startedBy.face.machine"),
    ("facts", "children[].face.machine"),
    ("history_list", "up.*.face.machine"),
    ("groups_read", "groups[].members[].face.machine"),
    ("groups_read", "pinned[].face.machine"),
    // 状态一句那两格（会走的 · 悬停句）只有 watcher 推的活会话脸、记录读完之后才带：冷读的脸（血缘 · 需手动行 · 清单行 · 组员）、
    // 宣告那一帧（记录还在预读）、离开那一帧（不活了）都不带。
    ("facts", "startedBy.face.clock"),
    ("facts", "startedBy.face.peek"),
    ("facts", "children[].face.clock"),
    ("facts", "children[].face.peek"),
    ("session_added", "face.clock"),
    ("session_added", "face.peek"),
    ("session_left", "face.clock"),
    ("session_left", "face.peek"),
    ("history_list", "up.*.face.clock"),
    ("history_list", "up.*.face.peek"),
    ("groups_read", "groups[].members[].face.clock"),
    ("groups_read", "groups[].members[].face.peek"),
    ("groups_read", "pinned[].face.clock"),
    ("groups_read", "pinned[].face.peek"),
    ("history_list", "up.*.face.account"),
    // 在等的那一份只经状态一句那一口进脸（`saying`，只有 watcher 推的活会话脸带）：冷读的脸 · 宣告 · 离开那一帧都不带。
    ("facts", "startedBy.face.needs"),
    ("facts", "children[].face.needs"),
    // 上一条请求怎么收的场（`askEnd`）同理：只经后端 `ended` 那一口填活会话的脸（状态帧）；
    // 冷读的脸（血缘 · 清单行 · 组员 · 栏上那一条）不带，宣告那一帧同 `needs` 不带，离开那一帧不活了也不带。
    ("facts", "startedBy.face.askEnd"),
    ("facts", "children[].face.askEnd"),
    ("session_added", "face.askEnd"),
    ("session_left", "face.askEnd"),
    ("history_list", "up.*.face.askEnd"),
    ("groups_read", "groups[].members[].face.askEnd"),
    ("groups_read", "pinned[].face.askEnd"),
    // 栏上那一条的脸同组员那一张（冷读来的）：状态一句那两格 · 在等的 · 机器那一枚 · 发帧时刻 · 收场都不带。
    ("groups_read", "bar[].face.askEnd"),
    ("groups_read", "bar[].face.clock"),
    ("groups_read", "bar[].face.peek"),
    ("groups_read", "bar[].face.needs"),
    ("groups_read", "bar[].face.machine"),
    ("groups_read", "bar[].face.sentAt"),
    // 发帧时刻只在会话三帧写出那一下盖（`FrameExit::stamp_at`）：回包里冷读的脸不带。
    ("facts", "startedBy.face.sentAt"),
    ("facts", "children[].face.sentAt"),
    ("history_list", "up.*.face.sentAt"),
    ("groups_read", "groups[].members[].face.sentAt"),
    ("groups_read", "pinned[].face.sentAt"),
    ("session_added", "face.needs"),
    ("session_left", "face.needs"),
    ("history_list", "up.*.face.needs"),
    ("groups_read", "groups[].members[].face.needs"),
    ("groups_read", "pinned[].face.needs"),
    // 清单行是冷读出来的：被顶替那一格只有离开那一帧带。
    ("history_list", "up.*.face.life.by"),
    // 离开那一帧的脸是那台照活会话表现写的、手上没有容器那一格：「看它的终端」接哪个终端的句柄恒缺（交了由那台认）。
    ("session_left", "face.can.view.open.terminal"),
    // 组员那张脸是各台照清单那一行冷读出来的、没有容器那一格：号恒缺（固定 · 栏上那一条取的是同一张）。
    ("groups_read", "groups[].members[].face.account"),
    ("groups_read", "pinned[].face.account"),
    ("groups_read", "bar[].face.account"),
    // 调用那一份行差从入参算，不知道在文件第几行：行号恒缺（结果那一份才带真行号）。
    ("record", "{t=reply}.steps.*.body.diff.rows[].oldNo"),
    ("record", "{t=reply}.steps.*.body.diff.rows[].newNo"),
    // 结果那一份行差照那一家给的逐段改动画，不自己逐行比：降级那一句恒缺（调用那一份才会带）。
    ("record", "{t=said}.results.*.patch.notice"),
];

/// ★ 样本把每一格都露出来了：没有 `None`、没有空列表（不然那一格在目录里就漏了）；空着的只许是 [`NEVER_WRITTEN`] 登记的，登记的也确实空着。
/// 一行里空、别的行或别的样本里有项的列表（如隐藏组的 `into`：隐藏组嵌不进别的组）不算漏：那张列表的项在目录里（同缺格由别的样本填的那一条，`cells_of`）。
#[test]
fn every_specimen_fills_every_cell() {
    for p in products() {
        let (cells, holes) = cells_of(p);
        let waived: BTreeSet<String> = NEVER_WRITTEN
            .iter()
            .filter(|(n, _)| *n == p.name)
            .map(|(_, c)| format!("{c}: absent"))
            .collect();
        let filled_elsewhere = |h: &str| {
            h.strip_suffix(": empty list").is_some_and(|at| {
                let items = format!("{at}[]");
                cells.iter().any(|c| {
                    c.path
                        .strip_prefix(&items)
                        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '[']))
                })
            })
        };
        let left: BTreeSet<String> = holes
            .iter()
            .filter(|h| !waived.contains(*h) && !filled_elsewhere(h))
            .cloned()
            .collect();
        assert!(left.is_empty(), "成品 {} 的样本没写全：{left:#?}", p.name);
        let stale: Vec<&String> = waived.iter().filter(|w| !holes.contains(*w)).collect();
        assert!(
            stale.is_empty(),
            "成品 {} 登记了从不写、样本里却写了：{stale:#?}",
            p.name
        );
        assert!(!cells.is_empty(), "成品 {} 一格都没有", p.name);
    }
}

/// ★★ 目录对真代码写出来的成品（跨语言金样），两向：金样里见到的每一格都在目录里；目录里的每一格在金样里都见得到。
#[test]
fn the_catalog_equals_the_cells_real_products_serialize() {
    for p in products() {
        let cat = catalog_of(p.name);
        let real = seen_all(p.name, &corpus(p.name));
        assert!(
            !real.is_empty(),
            "成品 {} 的金样一份都没读到 —— 本条在空转",
            p.name
        );
        let missing: Vec<&String> = real
            .iter()
            .filter(|r| !gens(r).iter().any(|g| cat.contains_key(g)))
            .collect();
        let real: BTreeSet<String> = real.iter().flat_map(|r| gens(r)).collect();
        assert!(
            missing.is_empty(),
            "成品 {} 线上有、目录里没有的格：{missing:#?}",
            p.name
        );
        let unseen: Vec<&String> = cat.keys().filter(|k| !real.contains(*k)).collect();
        assert!(
            unseen.is_empty(),
            "成品 {} 目录里有、金样里见不到的格：{unseen:#?}",
            p.name
        );
    }
}

/// ★★ 走查器没走歪：目录 ＝ 同一批样本经 `serde_json` 真写出来的格，两向相等（判别格 · 表 · 透传的一团按目录认）。
#[test]
fn the_catalog_is_what_serde_writes_for_the_specimens() {
    for p in products() {
        let cat = catalog_of(p.name);
        let wire: Vec<Value> = (p.specimens)().into_iter().map(|s| s.unwrap().1).collect();
        let real = seen_all(p.name, &wire);
        let missing: Vec<&String> = real
            .iter()
            .filter(|r| !gens(r).iter().any(|g| cat.contains_key(g)))
            .collect();
        assert!(
            missing.is_empty(),
            "成品 {} 线上写了、目录里没有：{missing:#?}",
            p.name
        );
        let real: BTreeSet<String> = real.iter().flat_map(|r| gens(r)).collect();
        let extra: Vec<&String> = cat.keys().filter(|k| !real.contains(*k)).collect();
        assert!(
            extra.is_empty(),
            "成品 {} 目录里有、线上没写：{extra:#?}",
            p.name
        );
    }
}

/// 写好的字与语气由类型说，不按名字猜：同叫 `text`，原文是值、核心写的是字。
#[test]
fn a_cell_is_text_only_when_its_type_says_so() {
    let kind = |p: &str, c: &str| {
        catalog_of(p)
            .get(c)
            .unwrap_or_else(|| panic!("{p} 里没有 {c}"))
            .kind
    };
    assert_eq!(kind("facts", "tokens.text"), "text");
    assert_eq!(kind("record", "timeText"), "text");
    assert_eq!(kind("record", "{t=said}.blocks[type=text].text"), "value");
    assert_eq!(kind("record", "{t=title}.text"), "value");
    assert_eq!(kind("facts", "lastSay.text"), "value");
    assert_eq!(kind("session_status", "face.clock.text"), "text");
    assert_eq!(catalog_of("session_status")["face.clock.from"].ty, "number");
}

/// 文案表里一条的样子：字面段与占位（`{名}`，占位处任意非空）交替；字面段去掉了空白（取文口在接缝上补 / 删的那一个空格可有可无）。
enum Frag {
    Lit(String),
    Hole,
}

/// 文案表里每一条 `zh` 的样子（键 · 段）：字面部分少于两个字的不收。
fn copy_shapes() -> Vec<(String, Vec<Frag>)> {
    let table: Value = serde_json::from_str(copy_core::TABLE_JSON).unwrap();
    let entries = table["entries"].as_object().expect("文案表没有 entries");
    let mut out = Vec::new();
    for (key, e) in entries {
        let Some(zh) = e["zh"].as_str() else { continue };
        let mut frags = Vec::new();
        let mut lit = String::new();
        let mut rest = zh;
        while let Some(open) = rest.find('{') {
            lit.push_str(&rest[..open]);
            let after = &rest[open + 1..];
            match after.find('}') {
                Some(close)
                    if close > 0
                        && after[..close]
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '_') =>
                {
                    frags.push(Frag::Lit(std::mem::take(&mut lit)));
                    frags.push(Frag::Hole);
                    rest = &after[close + 1..];
                }
                _ => {
                    lit.push('{');
                    rest = after;
                }
            }
        }
        lit.push_str(rest);
        frags.push(Frag::Lit(lit));
        for f in &mut frags {
            if let Frag::Lit(s) = f {
                s.retain(|c| !c.is_whitespace());
            }
        }
        // 字面部分只算字母 · 数字 · 汉字（`{a} · {b}` · `「{x}」` 这种只剩标点的什么都对得上）。
        let lit_chars: usize = frags
            .iter()
            .map(|f| match f {
                Frag::Lit(s) => s.chars().filter(|c| c.is_alphanumeric()).count(),
                Frag::Hole => 0,
            })
            .sum();
        if lit_chars >= 2 {
            out.push((key.clone(), frags));
        }
    }
    assert!(
        out.len() > 1000,
        "文案表只认出 {} 条 —— 读法坏了",
        out.len()
    );
    out
}

/// 一段字与那一条样子整句对得上（去掉空白比）。
fn whole_match(frags: &[Frag], text: &str) -> bool {
    match frags.split_first() {
        None => text.is_empty(),
        Some((Frag::Lit(s), rest)) => text
            .strip_prefix(s.as_str())
            .is_some_and(|t| whole_match(rest, t)),
        Some((Frag::Hole, _)) if text.is_empty() => false,
        Some((Frag::Hole, rest)) => text
            .char_indices()
            .skip(1)
            .map(|(i, _)| i)
            .chain([text.len()])
            .any(|i| whole_match(rest, &text[i..])),
    }
}

/// 这段字是文案表里哪一条写的（整句对得上的头一条的键）。
fn written_by_table<'a>(shapes: &'a [(String, Vec<Frag>)], text: &str) -> Option<&'a str> {
    let flat: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    if flat.is_empty() {
        return None;
    }
    shapes
        .iter()
        .find(|(_, f)| whole_match(f, &flat))
        .map(|(k, _)| k.as_str())
}

/// 核心照文案表写、类型却还是字符串的格（成品 · 目录路径）：欠账，只许减（改成 `Words` 就删掉那一行）。
const WORDS_DEBT: &[(&str, &str)] = &[
    ("facts", "children[].hidden.said"),
    ("facts", "startedBy.hidden.said"),
    ("facts", "touchedText"),
    ("needs_row", "hidden.said"),
    ("read_row", "cells[].cells[].state.note"),
    ("session_added", "hidden.said"),
    ("history_list", "up.*.hidden.said"),
    // 没有标题的那一行照文案表写「无消息的会话」，有标题的是原值：同一格两种来处。
    ("history_list", "up.*.title"),
    // 隐藏组的组名照文案表写，别的组名是用户起的：同一格两种来处。
    ("groups_read", "groups[].name"),
    ("quota_read", "reason"),
    // 「文件与数据」那一份：家里那几样 · 待办各格的字都照文案表写，类型还是字符串。
    ("data_report", "own[].what"),
    ("data_report", "todo[].loc"),
    ("data_report", "todo[].name"),
    ("data_report", "todo[].said"),
    ("data_report", "todo[].steps[]"),
    ("data_report", "todo[].tag.text"),
    ("data_report", "todo[].why"),
    // 扩展页那张表：组头 · 图例 · 本机那一列的名字 · 各格与各处的那一句 · 说明行都照文案表写，类型还是字符串。
    ("ext_list", "knownTitle"),
    ("ext_list", "legend[].said"),
    ("ext_list", "machines[].name"),
    ("ext_list", "rows[].cells[].bring.targets[].note"),
    ("ext_list", "rows[].cells[].note"),
    ("ext_list", "rows[].cells[].places[].said"),
    ("ext_list", "rows[].cells[].said"),
    ("ext_list", "rows[].detail[].label"),
    ("ext_list", "rows[].detail[].value"),
    ("ext_list", "rows[].kindSaid"),
    ("ext_list", "rows[].known.from"),
    ("ext_list", "rows[].known.note"),
];

/// 夹具里的原值恰好与某条文案同字（号名 `work` · 窗口键 `5h` · 宿主 `tmux` · 造的标题），不是核心写的字。
const RAW_LIKE_COPY: &[(&str, &str)] = &[
    ("record", "{t=said}.who.speaker{kind=agentMessage}.from"),
    ("session_added", "container.host"),
    ("history_list", "up.*.aiTitle"),
    ("history_list", "up.*.lastAccount"),
    ("groups_read", "groups[].members[].facts.account"),
    ("groups_read", "pinned[].facts.account"),
    ("groups_read", "bar[].facts.account"),
    ("quota_read", "accounts[].account"),
    ("quota_read", "accounts[].slots[].slot"),
    ("quota_read", "accounts[].usage.slot"),
    ("quota_read", "accounts[].windows[].key"),
    ("quota_read", "candidates[].account"),
    ("quota_read", "unseen[].usage.slot"),
    // 线上回包金样的结构占位 `agent-x` 撞上一条只剩占位与「-x」的文案。
    ("terminals_list", "terminals[].session.agent"),
    // 位置那一格的判别值 `project` 与一条文案同字。
    ("ext_list", "rows[].cells[].bring.scope.from.level"),
    ("ext_list", "rows[].cells[].bring.scope.to.level"),
    ("ext_list", "rows[].cells[].bring.targets[].at.level"),
    ("ext_list", "rows[].cells[].places[].at.level"),
];

/// ★ 核心写好的字由类型说：目录记成 `value`、类型是字符串的格，真成品里的值不该是文案表写出来的整句（那一格该是 `Words`）；
/// 还没改的登在 [`WORDS_DEBT`]，夹具原值撞上文案的登在 [`RAW_LIKE_COPY`]，两向相等。
#[test]
fn a_cell_the_copy_table_writes_is_words() {
    let shapes = copy_shapes();
    // 正控：组头那一格的真写法认得出；原值认不出。
    let count = copy_core::copy_text("history.group.count", &[("n", "3")]);
    assert!(
        written_by_table(&shapes, &count).is_some(),
        "认法坏了：{count:?} 没认出是文案表写的"
    );
    for raw in [
        "3f2a9c1e-0000-4000-8000-000000000000",
        "/home/u/work",
        "-w",
        "make test-all",
    ] {
        assert_eq!(
            written_by_table(&shapes, raw),
            None,
            "原值 {raw:?} 被认成了文案"
        );
    }
    let mut found = BTreeSet::new();
    let mut said = Vec::new();
    for p in products() {
        let cat = catalog_of(p.name);
        for (path, vals) in seen_values(p.name, &corpus(p.name)) {
            let Some(c) = gens(&path).iter().find_map(|g| cat.get(g)) else {
                continue;
            };
            if c.kind != "value" || c.ty != "string" {
                continue;
            }
            if let Some((v, k)) = vals
                .iter()
                .find_map(|v| written_by_table(&shapes, v).map(|k| (v, k)))
            {
                found.insert((p.name, path.clone()));
                said.push(format!("{} · {path} = {v:?}（{k}）", p.name));
            }
        }
    }
    let known: BTreeSet<(&str, String)> = WORDS_DEBT
        .iter()
        .chain(RAW_LIKE_COPY)
        .map(|(p, c)| (*p, c.to_string()))
        .collect();
    let extra: Vec<&String> = said
        .iter()
        .filter(|s| {
            !known
                .iter()
                .any(|(p, c)| s.starts_with(&format!("{p} · {c} = ")))
        })
        .collect();
    let gone: Vec<&(&str, String)> = known.difference(&found).collect();
    assert!(
        extra.is_empty() && gone.is_empty(),
        "值是文案表写的、类型却是字符串的格，与登记的对不上。\n  新出的（该是 `Words`；真是原值才登进 RAW_LIKE_COPY）：{extra:#?}\n  登记了、没再见到的（改好了就从名单删掉）：{gone:#?}"
    );
    assert_eq!(
        catalog_of("history_list")["head.info.groups[].countText"].kind,
        "text"
    );
}

/// ★ 格目录的金样 ＝ [`catalog`] 真写出来的那一份（出口不起后端也能读）。改了成品就重打。
///
/// 冻结的格（[`Product::frozen`]，目录里每格的 `frozen`）不许删、改名、换类别或类型：金样里标了冻结的每一格，
/// 目录里还得在、还冻结 —— 先于比对判，红在落现打那份之前，所以重打金样也不放行（要解冻得先手改金样，那是一次有意的协议变化）。
#[test]
fn the_golden_is_what_the_command_writes() {
    let now = catalog(products());
    let got = format!("{}\n", serde_json::to_string_pretty(&now).unwrap());
    let path = guard_core::addr::repo_root().join("tests/__fixtures__/cells-catalog.golden.json");
    let had: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_default())
        .unwrap_or(Value::Null);
    let cells = |v: &Value, name: &str| -> Vec<Value> {
        v["products"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|p| p["name"] == name)
            .and_then(|p| p["cells"].as_array().cloned())
            .unwrap_or_default()
    };
    let mut kept_any = 0;
    for p in products() {
        let kept: Vec<Value> = cells(&had, p.name)
            .into_iter()
            .filter(|c| c["frozen"] == true)
            .collect();
        kept_any += kept.len();
        let now = cells(&now, p.name);
        let lost: Vec<&Value> = kept.iter().filter(|c| !now.contains(c)).collect();
        assert!(
            lost.is_empty(),
            "成品 {} 冻结的格少了、换了样或解冻了（两个前端在读）：{lost:#?}",
            p.name
        );
    }
    assert!(
        kept_any >= 20,
        "落盘的金样里冻结的格只有 {kept_any} 个 —— 本条在空转"
    );
    test_meters::golden::assert_golden(
        "tests/__fixtures__/cells-catalog.golden.json",
        &got,
        "格目录与金样不一致",
    );
}

/// 只冻结几格的成品：点名的每一格都得是目录里真有的格（写错路径 ＝ 以为冻住了、其实什么也没冻）。
#[test]
fn every_named_frozen_cell_is_in_the_catalog() {
    let mut named = 0;
    for p in products() {
        if let Frozen::Cells(list) = frozen_of(p.name) {
            let cat = catalog_of(p.name);
            for c in list.iter() {
                named += 1;
                assert!(
                    cat.contains_key(*c),
                    "{} 冻结了一格目录里没有的 `{c}`",
                    p.name
                );
            }
        }
    }
    assert!(named >= 10, "按格冻结的只有 {named} 格 —— 本条在空转");
}

/// 冻结表与成品表一一对上：每件成品恰好一行（新成品要写明冻不冻，不许漏成「默认不冻」）。
#[test]
fn every_product_states_what_is_frozen_exactly_once() {
    let mut got: Vec<&str> = FROZEN.iter().map(|(n, _)| *n).collect();
    let mut want: Vec<&str> = products().map(|p| p.name).collect();
    got.sort_unstable();
    want.sort_unstable();
    assert_eq!(got, want);
}

// ── agent 挑法（`AGENT`）──────────────────────────────────────────────────────────

/// 挑法里的一条路径管到目录这一格：是它本身，或它的上一层（同一种写法，按段比）。
fn pick_covers(pick: &str, cell: &str) -> bool {
    cell == pick
        || cell
            .strip_prefix(pick)
            .is_some_and(|rest| rest.starts_with(['.', '[', '{']))
}

/// 登进格目录的每件成品恰有一份 agent 挑法：多登一件成品不补挑法 ⇒ 红（预设对它一格不去，agent 拿到的是整份界面成品）。
#[test]
fn every_product_has_exactly_one_agent_pick() {
    let mut got: Vec<&str> = AGENT.iter().map(|p| p.product).collect();
    got.sort_unstable();
    let mut want: Vec<&str> = products().map(|p| p.name).collect();
    want.sort_unstable();
    assert_eq!(got, want);
}

/// 挑法里去的每一格 · 截的每一处列表都是目录里的格（照出口的声明那一处校验），截的那几处真是列表或以 id 为键的表。
#[test]
fn every_agent_pick_names_cells_the_catalog_has() {
    for pick in AGENT {
        let v = serde_json::json!({"omit": {pick.product: pick.omit}});
        assert!(
            crate::stream::inbound::views::parse_view(&v).is_ok(),
            "{}: {:?}",
            pick.product,
            crate::stream::inbound::views::parse_view(&v).err()
        );
        let cat = catalog_of(pick.product);
        for (at, _) in pick.cut {
            assert!(
                at.ends_with("[]") && !at[..at.len() - 2].contains("[]"),
                "{}: 截的 `{at}` 不是一张不套在别的列表里的列表",
                pick.product
            );
            assert!(
                cat.keys().any(|c| c.starts_with(at)),
                "{}: 截的 `{at}` 目录里没有",
                pick.product
            );
            // 截下去的那一处，挑法自己不能先把它去掉（去掉了就没得截，`cut` 也就说了假话）
            assert!(
                !pick.omit.iter().any(|o| pick_covers(o, at)),
                "{}: `{at}` 又截又去",
                pick.product
            );
        }
    }
}

/// 截的那一处怎么续照命令翻不翻那张列表说：命令的续页游标收那张列表的名字（与 `cut.at` · 回包 `pages.<那张>`
/// 同名，照回包的名字交回 `after` 不被拒）⇒ `limit`；不收 ⇒ `view`（只能挑窄一点再问）。按列表翻页的只有
/// `history-facts`（游标 `FactsAfter`），别的成品截了一律 `view`。
#[test]
fn a_cut_list_resumes_by_limit_exactly_when_its_product_pages_it() {
    use crate::faces::sessions::history::history_face::FactsAfter;
    let pages = |product: &str, list: &str| {
        product == "facts"
            && serde_json::from_value::<FactsAfter>(serde_json::json!({ list: 0 })).is_ok()
    };
    for pick in AGENT {
        for (at, resume) in pick.cut {
            let list = at.trim_end_matches("[]");
            let paged = pages(pick.product, list);
            assert_eq!(
                resume.word(),
                if paged { "limit" } else { "view" },
                "{}: 截的 `{at}` 续法登错（续页游标{}收 `{list}`）",
                pick.product,
                if paged { "" } else { "不" }
            );
        }
    }
}

/// 语气只给界面上色：每件成品的每一格 `tone` 都在它的挑法里去掉。
#[test]
fn the_agent_pick_drops_every_tone() {
    for pick in AGENT {
        for (path, cell) in catalog_of(pick.product) {
            if cell.kind == "tone" {
                assert!(
                    pick.omit.iter().any(|o| pick_covers(o, &path)),
                    "{}: 语气 `{path}` 没去",
                    pick.product
                );
            }
        }
    }
}

/// 一份投影过的成品里出现的目录格（真路径照目录的写法对上：挑法提到外面的也认）。
fn catalog_cells_in(name: &str, vals: &[Value]) -> BTreeSet<String> {
    let cat = catalog_of(name);
    seen_all(name, vals)
        .into_iter()
        .filter_map(|p| gens(&p).into_iter().find(|g| cat.contains_key(g)))
        .collect()
}

/// ★ 每件成品经 `view: "agent"` 投影后剩下的格 ＝ 目录减去挑法点到的：样本每格都填了，所以少一格 · 多一格都看得见。
#[test]
fn the_agent_view_leaves_the_catalog_minus_the_pick() {
    let agent = crate::stream::inbound::views::parse_view(&serde_json::json!("agent"))
        .unwrap()
        .unwrap();
    for p in products() {
        let pick = AGENT.iter().find(|a| a.product == p.name).unwrap();
        let projected: Vec<Value> = (p.specimens)()
            .into_iter()
            .map(|s| {
                let mut w = s.unwrap().1;
                crate::faces::project::project(p.name, &mut w, &agent);
                w
            })
            .collect();
        let got = catalog_cells_in(p.name, &projected);
        let want: BTreeSet<String> = catalog_of(p.name)
            .into_keys()
            .filter(|c| !pick.omit.iter().any(|o| pick_covers(o, c)))
            .collect();
        assert_eq!(
            got.symmetric_difference(&want).collect::<Vec<_>>(),
            Vec::<&String>::new(),
            "{}",
            p.name
        );
    }
}

/// 各件成品的真样子（跨语言金样 ＋ 真代码现造的那几份）经 agent 预设前后的字节数：印出来（`--nocapture`），并钉住有挑法的那几件真变小了、没有一件变大。
#[test]
fn the_agent_view_shrinks_every_product_it_picks_from() {
    let agent = crate::stream::inbound::views::parse_view(&serde_json::json!("agent"))
        .unwrap()
        .unwrap();
    for p in products() {
        let pick = AGENT.iter().find(|a| a.product == p.name).unwrap();
        let vals = corpus(p.name);
        let before: usize = vals.iter().map(|v| v.to_string().len()).sum();
        let after: usize = vals
            .iter()
            .map(|v| {
                let mut w = v.clone();
                crate::faces::project::project(p.name, &mut w, &agent);
                w.to_string().len()
            })
            .sum();
        eprintln!(
            "agent-bytes {:<16} {:>3} 份 {:>8} → {:>8}（{:+.0}%）",
            p.name,
            vals.len(),
            before,
            after,
            (after as f64 / before as f64 - 1.0) * 100.0
        );
        assert!(after <= before, "{}: {before} → {after}", p.name);
        if !pick.omit.is_empty() {
            assert!(after < before, "{}: 挑法一格没去到真成品上", p.name);
        }
    }
}

/// 截了往回包根上写的那一格 `cut` 不撞任何成品自己的格。
#[test]
fn no_product_has_a_root_cell_named_cut() {
    for p in products() {
        for c in catalog_of(p.name).keys() {
            assert!(!pick_covers("cut", c), "{}: {c}", p.name);
        }
    }
}
