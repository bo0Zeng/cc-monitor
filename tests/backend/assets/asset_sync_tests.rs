//! `asset_sync.rs` 的判据：一趟「拉 · 并 · 推」做对了、只推对面缺的、变了才扇出。
//!
//! 守的要求：「本机后端在本机看见一个skill并记录下来, 就会和远端后端同步」
//! ＋「目录自动同步，装要你点」· 「观测方沿它本来就拥有的那条连接去拉被观测方」（零新通道）。
//!
//! # 买到的
//!
//! - 两台各自真目录文件（临时目录）上跑完整一趟：本机与对面并完之后**机器集合与各台代数两向相等**；推的恰好是对面缺 / 旧的那几台。
//! - 第二趟零移动（幂等）；本机因一趟变了 ⇒ 对可达表里其余每台各一趟（恰好一层）。
//! - 推的命令形状只此一处拼；**真 `sh`** 把管进去的载荷原样读回（带单引号 / 换行 / 非 ASCII —— 异源：真 shell 对我们的引号）。
//! - 切块：每块不超上限、单台超了就说出来不推（纯函数，逐格相等）。
//!
//! # 买不到的
//!
//! - 🔴 **真远端**：对面是替身（解析命令、在另一个临时目录上跑同一个写口）；`DialRemote` 那条 capture 没对真 sshd 跑过。
//! - 远端登录 shell 不是 POSIX（fish 之类）⇒ 管道 ＋ 单引号那一形不成立 —— 与 monitor 起远端后端那条命令同一个假设。
//! - 🔴 真 Windows 远端：不在承诺面。

use super::*;

// 线上那一份入参经 typed 那一处收（同分派），再交本体；回包写成线上那一份（下面几条按格读）。
async fn answer_with(
    args: &Value,
    fold: Fold,
    remote: &dyn Remote,
    table: &Table,
) -> Result<Value, crate::common::said::Said> {
    let req: AssetsSyncReq = crate::wire::typed::take(args).map_err(|f| f.coded("bad_args"))?;
    super::answer_with(&req, fold, remote, table)
        .await
        .map(|r| serde_json::to_value(r).unwrap())
}

/// 写句柄：家目录 ＝ 那份目录文件上两级（`<家>/.cc-monitor/assets-catalog.json`）。
fn own_at(file: &std::path::Path) -> crate::platform::fs::Own {
    crate::platform::fs::Own::issue_at(
        file.parent()
            .and_then(std::path::Path::parent)
            .expect("两级"),
    )
}
// 这三样原先由 `asset_sync.rs` 顺带引入（`Remote` trait 的签名要它们）；那一跳搬去 `remote_ask` 之后测试自己引。
use crate::assets::asset_catalog::{self as cat, Asset, ExtKind};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::sync::Mutex;

fn skills(names: &[&str]) -> cat::Scanned {
    cat::Scanned {
        assets: names
            .iter()
            .map(|n| Asset {
                agent: None,
                kind: ExtKind::Skill,
                name: (*n).into(),
                project: None,
                dir: None,
                digest: format!("d-{n}"),
                summary: json!({}),
                off: false,
            })
            .collect(),
        ..cat::Scanned::default()
    }
}

/// 一台机器 = 一份目录文件 ＋ 一份固定的「现扫」结果。
#[derive(Clone)]
struct Machine {
    path: PathBuf,
    scan: Vec<&'static str>,
    label: &'static str,
}

impl Machine {
    fn new(dir: &Path, name: &'static str, scan: Vec<&'static str>) -> Self {
        std::fs::create_dir_all(dir.join(name)).expect("那台的家");
        Machine {
            path: dir
                .join(name)
                .join(".cc-monitor")
                .join(relay_route_core::file_name_of(
                    relay_route_core::ASSET_CATALOG_REL,
                )),
            scan,
            label: name,
        }
    }
    fn update(&self, incoming: Option<&Value>) -> Result<Value, crate::common::said::Said> {
        let inc = incoming.map(|c| {
            let c: cat::CatalogIn = serde_json::from_value(c.clone()).expect("载荷形状");
            cat::machines_of(c.machines).expect("载荷形状")
        });
        cat::update_at(&own_at(&self.path), skills(&self.scan), self.label, inc)
            .map(|r| serde_json::to_value(r).unwrap())
    }
    fn fold(&self) -> Fold {
        let me = self.clone();
        Arc::new(move |req: cat::AssetsCatalogMergeReq| {
            let inc = cat::machines_of(req.catalog.machines).expect("载荷形状");
            cat::update_at(&own_at(&me.path), skills(&me.scan), me.label, Some(inc))
        })
    }
    fn gens(&self) -> BTreeMap<String, u64> {
        let v = self.update(None).unwrap();
        v["machines"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| {
                (
                    m["id"].as_str().unwrap().to_string(),
                    m["gen"].as_u64().unwrap(),
                )
            })
            .collect()
    }
}

/// 替身对面：按拨号请求里的 `host` 找到那台，照命令跑同一个写口。记下它收过的每一条命令（连同写进 stdin 的那一行）。
struct FakeRemotes {
    by_host: BTreeMap<String, Machine>,
    seen: Mutex<Vec<(String, String)>>,
    stdins: Mutex<Vec<Option<String>>>,
}

impl Remote for FakeRemotes {
    fn run<'a>(
        &'a self,
        dial: &'a Value,
        command: String,
        stdin: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send + 'a>> {
        Box::pin(async move {
            let host = dial["host"].as_str().unwrap().to_string();
            self.seen
                .lock()
                .unwrap()
                .push((host.clone(), command.clone()));
            self.stdins.lock().unwrap().push(stdin.clone());
            let m = self.by_host.get(&host).ok_or("没这台")?;
            if command == pull_command() {
                assert_eq!(stdin, None, "拉那一趟不写 stdin");
                return m.update(None).map(|v| v.to_string()).map_err(|e| e.said);
            }
            // 推那一趟：命令行逐字 == `<落点> --assets-catalog-merge --stdin-line`（不含载荷），载荷恰好一行进 stdin。
            if command != push_command() {
                return Err(format!("认不出的命令：{command}"));
            }
            let line = stdin.ok_or("推那一趟没写 stdin")?;
            let payload = line
                .strip_suffix('\n')
                .ok_or("stdin 那一行没有换行收尾（对面只读一行，等不到换行就一直等）")?;
            assert!(!payload.contains('\n'), "载荷不止一行 ⇒ 对面只读得到第一行");
            let v: Value = serde_json::from_str(payload).map_err(|e| e.to_string())?;
            m.update(Some(&v["catalog"]))
                .map(|v| v.to_string())
                .map_err(|e| e.said)
        })
    }
}

/// 机器表里的一台：名字 `o-<地址>`（组成的拨号请求里 `host` 是地址，替身按它找那台）。
fn far(host: &str) -> crate::dial::Host {
    named(&format!("o-{host}"), host)
}

fn named(name: &str, host: &str) -> crate::dial::Host {
    <crate::dial::Host as serde::Deserialize>::deserialize(
        &json!({ "label": name, "host": host, "port": 22, "user": "u" }),
    )
    .unwrap()
}

/// 这几台的机器表（照给的先后）。
fn table_of(hosts: &[&str]) -> Table {
    Table::of(hosts.iter().map(|h| far(h)).collect())
}

fn sync_args(host: &str) -> Value {
    json!({ "origin": format!("o-{host}") })
}

#[tokio::test]
async fn one_sync_pulls_merges_and_pushes_exactly_what_the_other_side_lacks() {
    let d = test_home::scratch("one");
    let local = Machine::new(&d, "local", vec!["a"]);
    let remote = Machine::new(&d, "remote", vec!["b"]);
    let lid = local.update(None).unwrap()["self"]
        .as_str()
        .unwrap()
        .to_string();
    let rid = remote.update(None).unwrap()["self"]
        .as_str()
        .unwrap()
        .to_string();
    // 本机早知道 X@3；对面知道 X@5 与 Y@1。
    let snap = |id: &str, gen: u64| json!({"machines":[{"id":id,"label":id,"gen":gen,"seenAt":0,"assets":[]}]});
    local.update(Some(&snap("X", 3))).unwrap();
    remote.update(Some(&snap("X", 5))).unwrap();
    remote.update(Some(&snap("Y", 1))).unwrap();

    let fakes = FakeRemotes {
        by_host: [("r".to_string(), remote.clone())].into(),
        seen: Mutex::new(vec![]),
        stdins: Mutex::new(vec![]),
    };
    let table = table_of(&["r"]);
    let out = answer_with(&sync_args("r"), local.fold(), &fakes, &table)
        .await
        .expect("一趟");
    let row = &out["synced"][0];
    assert_eq!(out["self"], json!(lid), "回本机目录的 id");
    assert_eq!(row["error"], Value::Null, "{out}");
    assert_eq!(row["peer"], json!(rid));
    assert_eq!(row["changed"], json!(true));
    assert_eq!(
        row["pushed"],
        json!(1),
        "只该推本机自己那一格（X 对面更新、Y 本来就是对面给的）：{out}"
    );

    let want: BTreeMap<String, u64> = [
        (lid.clone(), 1),
        (rid.clone(), 1),
        ("X".into(), 5),
        ("Y".into(), 1),
    ]
    .into();
    assert_eq!(local.gens(), want, "本机并完");
    assert_eq!(remote.gens(), want, "对面并完");
    assert_eq!(
        out["reach"],
        json!([{ "origin": "o-r", "machine": rid }]),
        "可达表记下了对面的 id"
    );
    // 恰好两条命令：一拉、一推
    let seen = fakes.seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 2, "{seen:?}");
    assert_eq!(seen[0].1, pull_command());

    // 第二趟：零移动
    let again = answer_with(&sync_args("r"), local.fold(), &fakes, &table)
        .await
        .unwrap();
    assert_eq!(again["synced"][0]["changed"], json!(false));
    assert_eq!(again["synced"][0]["pushed"], json!(0));
    assert_eq!(local.gens(), want);
    let _ = std::fs::remove_dir_all(&d);
}

#[tokio::test]
async fn a_change_fans_out_once_to_every_other_reachable_machine() {
    let d = test_home::scratch("fan");
    let local = Machine::new(&d, "local", vec!["a"]);
    let r1 = Machine::new(&d, "r1", vec!["one"]);
    let r2 = Machine::new(&d, "r2", vec!["two"]);
    let id1 = r1.update(None).unwrap()["self"]
        .as_str()
        .unwrap()
        .to_string();
    let fakes = FakeRemotes {
        by_host: [
            ("r1".to_string(), r1.clone()),
            ("r2".to_string(), r2.clone()),
        ]
        .into(),
        seen: Mutex::new(vec![]),
        stdins: Mutex::new(vec![]),
    };
    let table = table_of(&["r2"]);
    answer_with(&sync_args("r2"), local.fold(), &fakes, &table)
        .await
        .unwrap();
    fakes.seen.lock().unwrap().clear();
    crate::dial::remote_ask::test_peers::add(&table, far("r1"));
    // r1 加进机器表：带来新东西 ⇒ 本机变了 ⇒ r2 也要拿到 r1 那一格
    let out = answer_with(&sync_args("r1"), local.fold(), &fakes, &table)
        .await
        .unwrap();
    let origins: Vec<&str> = out["synced"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["origin"].as_str().unwrap())
        .collect();
    assert_eq!(
        origins,
        vec!["o-r1", "o-r2"],
        "先连上的那台，再恰好一层扇出"
    );
    assert!(r2.gens().contains_key(&id1), "r2 没拿到 r1 那一格");
    // 不变就不扇出
    fakes.seen.lock().unwrap().clear();
    let quiet = answer_with(&sync_args("r1"), local.fold(), &fakes, &table)
        .await
        .unwrap();
    assert_eq!(
        quiet["synced"].as_array().unwrap().len(),
        1,
        "没变却扇出了：{quiet}"
    );
    // 本机自己那份变了（刚装了一个 skill）⇒ 哪怕这一台没带来新东西，也要扇出到其余每一台
    let changed_local = Machine {
        scan: vec!["a", "b"],
        ..local.clone()
    };
    let fan = answer_with(&sync_args("r1"), changed_local.fold(), &fakes, &table)
        .await
        .unwrap();
    assert_eq!(
        fan["synced"].as_array().unwrap().len(),
        2,
        "本机变了却没扇出：{fan}"
    );
    // 什么都没给 ⇒ 表里每台各一趟
    let all = answer_with(&json!({}), local.fold(), &fakes, &table)
        .await
        .unwrap();
    assert_eq!(all["synced"].as_array().unwrap().len(), 2);
    let _ = std::fs::remove_dir_all(&d);
}

#[tokio::test]
async fn a_failing_remote_is_said_and_nothing_is_pushed_to_it() {
    let d = test_home::scratch("fail");
    let local = Machine::new(&d, "local", vec!["a"]);
    let fakes = FakeRemotes {
        by_host: BTreeMap::new(),
        seen: Mutex::new(vec![]),
        stdins: Mutex::new(vec![]),
    };
    let table = table_of(&["gone"]);
    let out = answer_with(&sync_args("gone"), local.fold(), &fakes, &table)
        .await
        .unwrap();
    assert_eq!(out["synced"][0]["error"], json!("没这台"));
    assert_eq!(out["synced"][0]["pushed"], json!(0));
    assert_eq!(fakes.seen.lock().unwrap().len(), 1, "拉失败了不许再推");
    let _ = std::fs::remove_dir_all(&d);
}

/// 机器表里那一台组不成拨号请求（契约错：缺用户名）⇒ 那一行只摆「请求格式不对」那一句（没有详情位，诊断记进日志、不上句子）。
#[tokio::test]
async fn a_machine_that_cannot_be_dialed_is_said_in_one_clean_sentence() {
    let d = test_home::scratch("undialable");
    let local = Machine::new(&d, "local", vec!["a"]);
    let fakes = FakeRemotes {
        by_host: BTreeMap::new(),
        seen: Mutex::new(vec![]),
        stdins: Mutex::new(vec![]),
    };
    let broken = <crate::dial::Host as serde::Deserialize>::deserialize(
        &json!({ "label": "o-broken", "host": "broken", "port": 22, "user": " " }),
    )
    .unwrap();
    let out = answer_with(
        &sync_args("broken"),
        local.fold(),
        &fakes,
        &Table::of(vec![broken]),
    )
    .await
    .unwrap();
    assert_eq!(
        out["synced"][0]["error"],
        json!(copy_core::copy_text("beContract.malformed.say", &[]))
    );
    assert!(fakes.seen.lock().unwrap().is_empty(), "组不成还去问了");
    let _ = std::fs::remove_dir_all(&d);
}

#[tokio::test]
async fn half_given_arguments_are_refused() {
    let d = test_home::scratch("args");
    let local = Machine::new(&d, "local", vec![]);
    let fakes = FakeRemotes {
        by_host: BTreeMap::new(),
        seen: Mutex::new(vec![]),
        stdins: Mutex::new(vec![]),
    };
    let table = crate::dial::remote_ask::test_peers::empty();
    for bad in [
        json!({"origin": ""}),
        json!({"origin": "o", "dial": {"machine": {"host": "x", "user": "u"}}}),
    ] {
        let e = answer_with(&bad, local.fold(), &fakes, &table)
            .await
            .expect_err("收下了");
        assert_eq!(e.code.as_deref(), Some("bad_args"), "{bad}");
    }
    // 点名的那一台名字认不得（不是 `<local>`、机器表里也没有）⇒ 认不得那一份（点出写的名字、列出可选的），不说够不到，一次都不拨。
    let e = answer_with(&json!({"origin": "ghost"}), local.fold(), &fakes, &table)
        .await
        .expect_err("机器表里没有也收了");
    assert_eq!(e.code.as_deref(), Some("unknown_machine"));
    assert!(
        e.said.contains("ghost") && e.said.contains("<local>"),
        "{}",
        e.said
    );
    // 点名 `<local>`：认得，但本机不同步自己 ⇒ 够不到。
    let e = answer_with(&json!({"origin": "<local>"}), local.fold(), &fakes, &table)
        .await
        .expect_err("本机同步了自己");
    assert_eq!(e.code.as_deref(), Some("unreachable"));
    assert!(fakes.seen.lock().unwrap().is_empty());
    // 正控：机器表里有 ⇒ 只给 `origin` 就对那一台做一趟。
    crate::dial::remote_ask::test_peers::add(&table, named("o", "x"));
    let ok = answer_with(&json!({"origin": "o"}), local.fold(), &fakes, &table)
        .await
        .expect("机器表里有的也拒了");
    // 跨语言金样（「成品的两侧对拍」）：形状 == `assets-sync.golden.json`（id 与那一句错换成占位）；界面读同一份。
    let g: Value =
        serde_json::from_str(include_str!("../../__fixtures__/assets-sync.golden.json")).unwrap();
    let mut shape = ok.clone();
    shape["self"] = json!("<SELF>");
    shape["synced"][0]["error"] = json!("<ERR>");
    assert_eq!(shape, g["reply"], "`assets-sync` 成品与金样不相等：{ok}");
    fakes.seen.lock().unwrap().clear();
    assert!(fakes.seen.lock().unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn push_plan_chunks_under_the_cap_and_refuses_a_single_oversized_machine() {
    let m = |id: &str, gen: u64, pad: usize| -> cat::CatalogMachine {
        serde_json::from_value(
            json!({"id": id, "label": "x".repeat(pad), "gen": gen, "seenAt": 0, "assets": []}),
        )
        .unwrap()
    };
    let third = PUSH_MAX_BYTES.as_len() / 3;
    let mine = cat::CatalogReply {
        self_id: "me".into(),
        machines: vec![
            m("me", 2, third),
            m("a", 1, third),
            m("b", 1, third),
            m("c", 4, 10),
            m("big", 1, PUSH_MAX_BYTES.as_len() + 1),
            m("them", 9, 10),
            m("old", 1, 10),
        ],
        rows: vec![],
        problems: vec![],
        changed: false,
        path: None,
    };
    let theirs = cat::CatalogIn {
        machines: vec![m("c", 4, 10), m("old", 3, 10)],
    };
    let (chunks, too_big) = push_plan(&mine, &theirs, Some("them"));
    let ids: Vec<Vec<&str>> = chunks
        .iter()
        .map(|c| c.iter().map(|x| x.id.as_str()).collect())
        .collect();
    assert_eq!(
        ids,
        vec![vec!["me", "a"], vec!["b"]],
        "对面自己 / 对面不旧的不推，按上限切块"
    );
    for c in &chunks {
        let len: usize = c.iter().map(|x| json!(x).to_string().len() + 1).sum();
        assert!(len <= PUSH_MAX_BYTES.as_len() + 1, "一块超了上限：{len}");
    }
    assert_eq!(too_big.len(), 1);
    assert!(too_big[0].contains("big"));
}

/// 推那一趟的**命令行里没有载荷**：不论载荷里有什么（单引号 · 反斜杠 · `$` · 反引号 · 中文），
/// 命令行逐字 == `relay_route_core::backend_line([--assets-catalog-merge, --stdin-line])`；载荷只经 stdin 走、恰好一行。
///
/// 要求：「远端命令走 POSIX shell 管道：与 monitor 起远端后端同一个假设；远端登录 shell 是 fish 之类就不成立。
/// 根治要给 CLI 面一个『只读一行 stdin』的入口」。此前的 `printf '%s\n' '<json>' | …` 把载荷过 POSIX 单引号拼进命令行 ——
/// fish 的单引号里 `\\` 与 `\'` 是转义，JSON 里的反斜杠会被吃掉一个；这一形已退役，本条钉它不回来。
#[test]
fn the_push_command_line_carries_no_payload_and_the_payload_rides_stdin_as_one_line() {
    let nasty =
        "{\"catalog\":{\"machines\":[{\"label\":\"it's \\\"x\\\" — 中文 $HOME `id` \\\\n\"}]}}";
    let cmd = push_command();
    assert_eq!(
        cmd,
        relay_route_core::backend_line(&[PUSH_FLAG, crate::wire::cli_words::STDIN_LINE_FLAG]),
        "推那一趟的命令行不是「后端路径 ＋ 两个旗标」"
    );
    // 命令行以固定落点打头（它自己带 `"$HOME"`）⇒ 查的是落点之后那一段。
    let tail = cmd
        .strip_prefix(relay_route_core::BACKEND_LANDING_SHELL)
        .expect("推那一趟的命令行不以后端落点打头");
    for frag in ["printf", "|", "machines", "中文", "$HOME"] {
        assert!(
            !tail.contains(frag),
            "命令行里出现了 `{frag}` —— 载荷（或管道）又回到命令行里了：{cmd}"
        );
    }
    let line = push_stdin(nasty);
    assert_eq!(
        line,
        format!("{nasty}\n"),
        "stdin 那一行 == 载荷原样 ＋ 一个换行"
    );
    assert_eq!(
        line.matches('\n').count(),
        1,
        "stdin 不是恰好一行 ⇒ 对面「只读一行」读不全"
    );
    // 命令行本身交给真 `sh` 也跑得通（后端换成 `echo`，印出来的就是那两个旗标）。
    let out = std::process::Command::new("sh")
        .arg("-c")
        .arg(push_command().replacen(relay_route_core::BACKEND_LANDING_SHELL, "echo", 1))
        .output()
        .expect("起 sh");
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        // 打头的 `--` 让那台的 `ccm` 当后端用（替身 `echo` 把它原样印出来）。
        format!(
            "-- {PUSH_FLAG} {}\n",
            crate::wire::cli_words::STDIN_LINE_FLAG
        )
    );
    assert_eq!(
        pull_command(),
        "\"$HOME\"/.cc-monitor/bin/ccm -- '--assets-catalog'"
    );
}

/// `assets-sync` 换形之前用旧代码钉的字节：回包（界面 · 壳读）与推过去的那一行载荷（远端那台的 CLI 面读，可能是旧版）。
/// 目录 id 换成 `<L>` / `<R>`，`seenAt`（现扫那一刻）换成 `<T>`。
#[tokio::test]
async fn the_sync_reply_and_the_pushed_line_keep_their_bytes() {
    let d = test_home::scratch("pin");
    let local = Machine::new(&d, "local", vec!["a"]);
    let remote = Machine::new(&d, "remote", vec!["b"]);
    let lid = local.update(None).unwrap()["self"]
        .as_str()
        .unwrap()
        .to_string();
    let rid = remote.update(None).unwrap()["self"]
        .as_str()
        .unwrap()
        .to_string();
    let fakes = FakeRemotes {
        by_host: [("r".to_string(), remote.clone())].into(),
        seen: Mutex::new(vec![]),
        stdins: Mutex::new(vec![]),
    };
    let table = table_of(&["r"]);
    let out = answer_with(&sync_args("r"), local.fold(), &fakes, &table)
        .await
        .expect("一趟");
    let norm = |s: &str| {
        let s = s.replace(&lid, "<L>").replace(&rid, "<R>");
        let mut o = String::new();
        let mut rest = s.as_str();
        while let Some(i) = rest.find("\"seenAt\":") {
            o.push_str(&rest[..i + 9]);
            rest = &rest[i + 9..];
            let n = rest
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(rest.len());
            o.push_str("<T>");
            rest = &rest[n..];
        }
        o.push_str(rest);
        o
    };
    let wire = |v: &Value| serde_json::to_string(v).unwrap();
    assert_eq!(
        norm(&wire(&serde_json::to_value(&out).unwrap())),
        r#"{"reach":[{"machine":"<R>","origin":"o-r"}],"self":"<L>","synced":[{"changed":true,"error":null,"origin":"o-r","peer":"<R>","pushed":1,"unsure":false}]}"#
    );
    let stdins = fakes.stdins.lock().unwrap().clone();
    assert_eq!(stdins.len(), 2, "一拉一推");
    assert_eq!(
        norm(stdins[1].as_deref().unwrap()),
        "{\"catalog\":{\"machines\":[{\"assets\":[{\"digest\":\"d-a\",\"kind\":\"skill\",\"name\":\"a\",\"summary\":{}}],\"ccm\":{\"digest\":\"d2389b2b919f2775\",\"names\":[\"ccm\",\"ccm-rotation\",\"cc-bus\"]},\"gen\":1,\"id\":\"<L>\",\"label\":\"local\",\"notes\":{},\"projectDirs\":[],\"seenAt\":<T>,\"sharedMcp\":false}]}}\n"
    );
    // 只给 `origin`、机器表里有 ⇒ 同一形；什么都没给 ⇒ 每台各一行。
    let all = answer_with(&json!({}), local.fold(), &fakes, &table)
        .await
        .unwrap();
    assert_eq!(
        norm(&wire(&serde_json::to_value(&all).unwrap())),
        r#"{"reach":[{"machine":"<R>","origin":"o-r"}],"self":"<L>","synced":[{"changed":false,"error":null,"origin":"o-r","peer":"<R>","pushed":0,"unsure":false}]}"#
    );
    // 那一趟没办成 ⇒ `error` 是那一句、`peer` 为 `null`。
    crate::dial::remote_ask::test_peers::add(&table, far("gone"));
    let gone = answer_with(&sync_args("gone"), local.fold(), &fakes, &table)
        .await
        .unwrap();
    assert_eq!(
        norm(&wire(&serde_json::to_value(&gone).unwrap())),
        r#"{"reach":[{"machine":"<R>","origin":"o-r"},{"machine":null,"origin":"o-gone"}],"self":"<L>","synced":[{"changed":false,"error":"没这台","origin":"o-gone","peer":null,"pushed":0,"unsure":false}]}"#
    );
    let _ = std::fs::remove_dir_all(&d);
}

// ── 常驻流接上那一刻：本机后端自己起这一趟（不经壳）──

/// 那台这一条连接转出来的第一行：它的 hello（`control::feeds` 在 `Event::Attached` 那一刻原样转）。
fn hello_of(machine: &str, commands: &[&str]) -> cmd_wire::frame::Relayed {
    let h = cmd_wire::frame::Hello {
        build_id: "b".into(),
        host_arch: "x86_64".into(),
        commands: commands.iter().map(|c| (*c).to_string()).collect(),
        ..Default::default()
    };
    cmd_wire::frame::Relayed::Line {
        machine: machine.into(),
        line: serde_json::to_string(&cmd_wire::frame::Frame::<Value>::Hello(h)).unwrap(),
    }
}

#[test]
fn only_a_hello_of_a_machine_that_takes_the_catalog_starts_a_sync() {
    use cmd_wire::frame::Relayed;
    use cmd_wire::Call as _;
    let takes = cat::AssetsCatalogMergeReq::NAME;
    assert_eq!(
        attached_to_sync(&hello_of("o-r", &["x", takes])),
        Some(("o-r", true)),
        "认得资产目录的那台一接上 ⇒ 对它起一趟"
    );
    assert_eq!(
        attached_to_sync(&hello_of("o-old", &["x"])),
        Some(("o-old", false)),
        "那台不认 ⇒ 不碰（照实记一行）"
    );
    let frame_line = Relayed::Line {
        machine: "o-r".into(),
        line: r#"{"kind":"session_left","sid":"s"}"#.into(),
    };
    assert_eq!(attached_to_sync(&frame_line), None, "流上别的帧不起");
    assert_eq!(
        attached_to_sync(&Relayed::Gap {
            machine: "o-r".into()
        }),
        None
    );
    assert_eq!(
        attached_to_sync(&Relayed::Ended {
            machine: "o-r".into()
        }),
        None
    );
}

#[tokio::test]
async fn a_relayed_hello_alone_runs_one_sync_against_that_machine() {
    use cmd_wire::Call as _;
    let d = test_home::scratch("attach");
    let local = Machine::new(&d, "local", vec!["a"]);
    let remote = Machine::new(&d, "remote", vec!["b"]);
    let fakes = Arc::new(FakeRemotes {
        by_host: [("r".to_string(), remote.clone())].into(),
        seen: Mutex::new(vec![]),
        stdins: Mutex::new(vec![]),
    });
    let table: &'static Table = Box::leak(Box::new(table_of(&["r"])));
    let as_remote: Arc<dyn Remote> = fakes.clone();
    // 不认的那台：不起
    assert!(on_relayed_with(
        &hello_of("o-r", &["x"]),
        local.fold(),
        as_remote.clone(),
        table
    )
    .is_none());
    assert!(fakes.seen.lock().unwrap().is_empty());
    // 只有一行 hello（没有壳、没有界面）⇒ 那一趟照起，拉 ＋ 推都对那台
    let run = on_relayed_with(
        &hello_of("o-r", &[cat::AssetsCatalogMergeReq::NAME]),
        local.fold(),
        as_remote,
        table,
    )
    .expect("认得资产目录 ⇒ 起一趟");
    let out = run.await.expect("那一趟跑完").expect("同步成了");
    assert_eq!(out.synced.len(), 1, "{out:?}");
    assert_eq!(out.synced[0].origin.to_string(), "o-r");
    let seen = fakes.seen.lock().unwrap().clone();
    assert_eq!(
        seen.first().map(|s| s.1.clone()),
        Some(pull_command()),
        "{seen:?}"
    );
    assert!(seen.iter().all(|(h, _)| h == "r"), "{seen:?}");
    let _ = std::fs::remove_dir_all(&d);
}

/// 拉照常；推那一趟写出去之后链路中途断（生产那一个对面见拨号核心收全那一趟 `Dropped` 交回的就是这个码）。
struct CutOnPush(FakeRemotes);

impl Remote for CutOnPush {
    fn run<'a>(
        &'a self,
        dial: &'a Value,
        command: String,
        stdin: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send + 'a>> {
        self.0.run(dial, command, stdin)
    }

    fn run_coded<'a>(
        &'a self,
        dial: &'a Value,
        command: String,
        stdin: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<String, crate::common::said::Said>> + Send + 'a>> {
        Box::pin(async move {
            if command == push_command() {
                return Err(crate::common::said::Said::new(
                    crate::dial::remote_ask::UNSURE,
                    "half".to_string(),
                ));
            }
            self.0
                .run(dial, command, stdin)
                .await
                .map_err(crate::common::said::Said::from)
        })
    }
}

/// ★ 推那一趟写出去之后断 ⇒ 那一行 `unsure` 为真、那一句是那台的「结果未知」，不说成读取失败；拉不成 ⇒ `unsure` 为假。
#[tokio::test]
async fn a_push_cut_after_it_went_out_is_unsure() {
    let d = test_home::scratch("cut");
    let local = Machine::new(&d, "local", vec!["a"]);
    let remote = Machine::new(&d, "remote", vec!["b"]);
    let cut = CutOnPush(FakeRemotes {
        by_host: [("r".to_string(), remote.clone())].into(),
        seen: Mutex::new(vec![]),
        stdins: Mutex::new(vec![]),
    });
    let table = table_of(&["r", "gone"]);
    let out = answer_with(&sync_args("r"), local.fold(), &cut, &table)
        .await
        .expect("一趟");
    let row = &out["synced"][0];
    assert_eq!(row["unsure"], json!(true), "{out}");
    assert_eq!(
        row["error"],
        json!(copy_core::copy_text(
            "beAssetSync.push.unsure",
            &[
                ("machine", "o-r"),
                (
                    "said",
                    &copy_core::copy_text("beRemoteAsk.run.linkCut", &[("machine", "o-r")])
                )
            ]
        )),
        "整句后端写好、点那台的名字、说结果未知：{out}"
    );
    let gone = answer_with(&sync_args("gone"), local.fold(), &cut, &table)
        .await
        .unwrap();
    assert_eq!(gone["synced"][0]["unsure"], json!(false), "{gone}");
    let _ = std::fs::remove_dir_all(&d);
}

/// ★ 一趟同步只现扫本机一次：本机写口照生产那一手（`merge_with`，现扫那一手计数），对面两台各并一次，扫的只有开头那一下。
#[tokio::test]
async fn one_sync_scans_this_machine_exactly_once() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let d = test_home::scratch("scanonce");
    let local = Machine::new(&d, "local", vec!["a"]);
    let r1 = Machine::new(&d, "r1", vec!["one"]);
    let r2 = Machine::new(&d, "r2", vec!["two"]);
    let fakes = FakeRemotes {
        by_host: [
            ("r1".to_string(), r1.clone()),
            ("r2".to_string(), r2.clone()),
        ]
        .into(),
        seen: Mutex::new(vec![]),
        stdins: Mutex::new(vec![]),
    };
    let table = table_of(&["r1", "r2"]);
    let scans = Arc::new(AtomicUsize::new(0));
    let fold: Fold = {
        let scans = scans.clone();
        let path = local.path.clone();
        Arc::new(move |req: cat::AssetsCatalogMergeReq| {
            let scan = || {
                scans.fetch_add(1, Ordering::SeqCst);
                skills(&["a"])
            };
            cat::merge_with(req, &own_at(&path), "local", &scan, 100)
        })
    };
    let out = answer_with(&json!({}), fold.clone(), &fakes, &table)
        .await
        .expect("第一趟");
    assert_eq!(out["synced"].as_array().unwrap().len(), 2, "{out}");
    assert_eq!(
        scans.load(Ordering::SeqCst),
        1,
        "第一趟（自己那一格还没有）扫了不止一次"
    );
    let again = answer_with(&sync_args("r1"), fold, &fakes, &table)
        .await
        .expect("第二趟");
    assert_eq!(again["synced"][0]["error"], Value::Null, "{again}");
    assert_eq!(scans.load(Ordering::SeqCst), 2, "第二趟扫了不止一次");
    let _ = std::fs::remove_dir_all(&d);
}
