//! sessions 那几件成品的格目录样本（登在 `registry/sessions.rs` 的 `products`）：全用成品自己的类型造
//! （编译器管住字段齐全；`None` / 空列表由格目录的判据管）。走查器住 `faces/cells_catalog.rs`。

use crate::agents::record::{Block, Body, Record, ReplyError, TitleBy};
use crate::agents::PlanTitleExt as _;
use crate::agents::{
    Answer, AskOption, AskQuestion, ChildRunTag, LineDiff, LineDiffKind, LineDiffRow, McpStatus,
    ResultKind, SaidPart, SessionActivity, Speaker, StepAsk, StepBody, StepResult, TextFold,
    ToolCard, ToolStep, UserText,
};
use crate::common::cells::Words;
use crate::faces::cells_catalog::{node_of, Specimen};
use crate::observe::recognize::facts::{
    LastSay, LimitFrom, McpTrouble, Needs, NeedsKind, PendingCall, RetryOutcome, RetryRun,
    SessionFacts, StepWait, TokenUse, UnclearWhy, UsageFact,
};
use crate::observe::recognize::index_row::IndexRow;
use crate::wire::{Frame, Life, SessionContainer, SessionFace};
use crate::wire::{FrameMake as _, SessionFaceExt as _};
use std::collections::BTreeMap;

fn s(v: &str) -> String {
    v.to_string()
}
fn some(v: &str) -> Option<String> {
    Some(v.to_string())
}
fn one<T>(k: &str, v: T) -> BTreeMap<String, T> {
    BTreeMap::from([(k.to_string(), v)])
}

fn speakers() -> Vec<Speaker> {
    vec![
        Speaker::Human,
        Speaker::SlashCommand {
            name: s("n"),
            args: s("a"),
        },
        Speaker::BashInput { command: s("c") },
        Speaker::BashOutput {
            stdout: s("o"),
            stderr: s("e"),
            stdout_fold: Some(fold()),
            stderr_fold: Some(fold()),
        },
        Speaker::CommandOutput,
        Speaker::TaskNotification {
            task_id: some("t"),
            status: some("s"),
            summary: some("m"),
            tool_use_id: some("u"),
            end: Some(cmd_wire::sessions::record::TaskEnd::Done),
            row: Some(Words(s("r"))),
        },
        Speaker::AgentMessage {
            from: some("f"),
            name: some("n"),
            handback: true,
            doc: Some(md_core::parse("b")),
        },
        Speaker::PeerSession {
            from: some("f"),
            doc: Some(md_core::parse("b")),
            title: Some(Words(s("t"))),
        },
        Speaker::Coordinator {
            doc: Some(md_core::parse("b")),
        },
        Speaker::AgentTask,
        Speaker::System { body: some("b") },
        Speaker::CompactSummary {
            title_text: Some(Words(s("t"))),
        },
        Speaker::Interrupt,
        Speaker::ToolResult,
    ]
}

fn who(speaker: Speaker) -> UserText {
    UserText {
        speaker,
        text: s("x"),
        parts: vec![SaidPart {
            text: s("p"),
            fold: Some(fold()),
        }],
    }
}

fn fold() -> TextFold {
    TextFold {
        shown: 1,
        total: 2,
        more: Words(s("m")),
    }
}

/// 行差：结果那一份带真行号；调用那一份从入参算，不知道在文件第几行（行号恒缺，`NEVER_WRITTEN` 登记）。
/// 降级那一句只有调用那一份会带（结果那一份不自己逐行比，同样登记）。
fn diff(numbered: bool) -> LineDiff {
    LineDiff {
        rows: vec![LineDiffRow {
            kind: LineDiffKind::Add,
            text: s("a"),
            old_no: numbered.then_some(1),
            new_no: numbered.then_some(1),
        }],
        shown: 1,
        truncated: true,
        added: 1,
        removed: 1,
        stat: Words(s("+1 −1")),
        notice: (!numbered).then(|| Words(s("cells capped"))),
        show_all_text: Some(Words(s("show all"))),
    }
}

fn result(answer: Answer) -> StepResult {
    StepResult {
        ok: true,
        rejected: true,
        lines: Some(1),
        added: Some(1),
        removed: Some(1),
        files: Some(1),
        answer: Some(answer),
        exit_code: Some(0),
        error: Some(Words(s("x"))),
        file: some("/f"),
        patch: Some(diff(true)),
        text: Words(s("t")),
        preview: some("p"),
        chars: Some(1),
        kind: Some(ResultKind::Handback),
        result_text: Some(Words(s("r"))),
    }
}

fn rec(body: Body) -> Record {
    let mut r = crate::agents::record::record(
        s("agent").into(),
        s("r"),
        some("2026-10-09T00:00:00Z"),
        body,
    );
    r.time_text = Some(Words(s("08:00")));
    r.at_ms = Some(1_791_504_000_000);
    r
}

pub fn record() -> Vec<Specimen> {
    let image = Block::Image {
        media_type: s("image/png"),
        bytes: 1,
        at: 0,
        n: 0,
    };
    let mut out: Vec<Record> = vec![
        rec(Body::Said {
            who: who(Speaker::Human),
            blocks: vec![
                Block::text(s("t")),
                Block::tool_result(
                    s("c"),
                    vec![Block::text(s("t")), image.clone()],
                    false,
                    copy_core::size_text,
                ),
                image,
            ],
            results: one("c", result(Answer::Approved)),
            cwd: some("/w"),
            attachments: Vec::new(),
        }),
        rec(Body::Said {
            who: who(Speaker::Human),
            blocks: vec![Block::text(s("t"))],
            results: one(
                "c",
                result(Answer::Picked {
                    options: vec![s("o")],
                }),
            ),
            cwd: some("/w"),
            attachments: Vec::new(),
        }),
        rec(Body::Reply {
            blocks: vec![
                crate::agents::record::prose("t"),
                crate::agents::beat::thinking(s("t")),
                Block::ToolUse {
                    id: s("c"),
                    name: s("Bash"),
                    input: serde_json::json!({}),
                },
            ],
            auto_reply: false,
            cards: one("c", ToolCard::Command),
            steps: [
                (
                    s("c"),
                    ToolStep {
                        tool: s("Bash"),
                        arg: some("ls"),
                        path: true,
                        note: some("n"),
                        file: some("/f"),
                        body: Some(StepBody::Command { line: s("l") }),
                        known: true,
                        text: Some(Words(s("t"))),
                        ask: Some(StepAsk::Questions {
                            questions: vec![AskQuestion {
                                header: some("h"),
                                question: s("q"),
                                multi: true,
                                options: vec![AskOption {
                                    label: s("l"),
                                    description: some("d"),
                                }],
                            }],
                        }),
                    },
                ),
                (
                    s("d"),
                    ToolStep {
                        tool: s("ExitPlanMode"),
                        arg: some("a"),
                        path: true,
                        note: some("n"),
                        file: some("/f"),
                        body: Some(StepBody::Changes { diff: diff(false) }),
                        known: true,
                        text: Some(Words(s("t"))),
                        ask: Some(StepAsk::Plan {
                            doc: md_core::parse("p"),
                            title: crate::agents::PlanTitle::written(),
                        }),
                    },
                ),
            ]
            .into_iter()
            .collect(),
            runs: one(
                "c",
                ChildRunTag {
                    label: s("l"),
                    kind: some("k"),
                },
            ),
            error: Some(ReplyError {
                status: Some(529),
                title: Words(s("t")),
            }),
        }),
        rec(Body::Retry {
            text: Some(Words(s("r"))),
        }),
        rec(Body::Title {
            text: s("t"),
            by: TitleBy::Agent,
        }),
    ];
    for sp in speakers() {
        out.push(rec(Body::Said {
            who: who(sp),
            blocks: vec![Block::text(s("t"))],
            results: one("c", result(Answer::Approved)),
            cwd: some("/w"),
            attachments: Vec::new(),
        }));
    }
    // 认不出的一行：两个原因各一个（`why` 是闭集的词，样本各给一种）。
    for why in [
        crate::agents::record::UnreadWhy::UnknownType,
        crate::agents::record::UnreadWhy::ParseFailed,
    ] {
        out.push(rec(face_core::record::unread_body(why, some("k"), "{}")));
    }
    out.iter().map(node_of).collect()
}

pub fn facts() -> Vec<Specimen> {
    let kinds = [
        NeedsKind::Approve,
        NeedsKind::Answer,
        NeedsKind::Plan,
        NeedsKind::Unknown,
    ];
    kinds
        .into_iter()
        .map(|kind| {
            let f = SessionFacts {
                forked_from: some("src"),
                touched_files: vec![s("/f")],
                touched_text: Some(s("t")),
                usage: Some(UsageFact::new(
                    1,
                    some("m"),
                    1,
                    (200_000, LimitFrom::Observed),
                )),
                model_text: Some(Words(s("m"))),
                model_pick: some("m"),
                project_dir: some("/w"),
                cwd_shown: Some(Words(s("~/w"))),
                project_name: some("w"),
                agent: Some("agent".into()),
                writers: vec![1],
                writers_line: Some(Words(s("w"))),
                forked_line: Some(Words(s("f"))),
                where_line: Some(Words(s("w"))),
                pending: vec![PendingCall {
                    id: s("c"),
                    name: s("Bash"),
                    what: some("ls"),
                    at: some("t"),
                    at_ms: Some(0),
                    state: StepWait::Unclear,
                    why: Some(UnclearWhy::NoWriter),
                    text: Some(Words(s("t"))),
                    why_text: Some(Words(s("w"))),
                }],
                last_say: Some(LastSay {
                    text: s("t"),
                    at: some("t"),
                    at_ms: Some(0),
                }),
                // 判不出种类的那一份界面答不了（`manualText`），别的答得了（`ask`）：互斥的两格各有一份填。
                needs: Some(needs(kind, kind != NeedsKind::Unknown)),
                handed_back: vec![s("a")],
                retries: vec![RetryRun {
                    id: s("r"),
                    outcome: RetryOutcome::Recovered,
                    text: Words(s("r")),
                }],
                notices: vec![crate::observe::recognize::facts::NoticeRun {
                    id: s("n"),
                    members: vec![s("n")],
                    hidden: vec![s("n")],
                    head: Some(Words(s("h"))),
                    failed: true,
                }],
                notice_log: Default::default(),
                permission_mode: some("default"),
                permission_mode_text: Some(Words(s("p"))),
                tokens: Some(TokenUse {
                    input: 1,
                    output: 1,
                    cache_read: 1,
                    cache_write5m: 1,
                    cache_write1h: 1,
                    requests: 1,
                    text: Words(s("1")),
                    last: None,
                }),
                bg_tasks: vec![crate::observe::recognize::facts::BgTask {
                    call: s("c"),
                    task: some("b"),
                    cmd: some("make"),
                    at: some("t"),
                }],
                background: Some(crate::observe::recognize::facts::Background {
                    text: Words(s("t")),
                    clock: Some(crate::observe::recognize::facts::Clock {
                        text: Words(s("t")),
                        from: 1,
                    }),
                    what: Some(Words(s("make"))),
                    count: 1,
                    tone: crate::common::cells::Tone::Busy,
                }),
                answer_off: Some(Words(s("o"))),
                auto_answer: Some(1),
                auto_answer_choices: vec![cmd_wire::sessions::asks::needs::AutoChoice {
                    min: 1,
                    text: Words(s("m")),
                }],
                ask_end: Some(cmd_wire::sessions::asks::needs::AskEnd {
                    id: s("i"),
                    said: Words(s("a")),
                    stays: true,
                }),
                mcp: [McpStatus::NeedsLogin, McpStatus::Failed, McpStatus::Pending]
                    .into_iter()
                    .map(|status| McpTrouble {
                        name: s("m"),
                        status,
                        detail: some("e"),
                        at: some("t"),
                    })
                    .collect(),
                started_by: Some(crate::observe::recognize::facts::Kin {
                    sid: s("k"),
                    title: s("t"),
                    face: SessionFace::of(Life::Live {
                        activity: Some(SessionActivity::Working),
                        host: None,
                    })
                    .housed_in(Some(&crate::wire::SessionContainer::Tmux {
                        terminal: Some(s("t")),
                    })),
                    hidden: crate::history::session_hidden::judge(
                        &crate::history::session_hidden::Facts {
                            hide: Some(crate::history::history_annotations::Hide::On),
                            ..Default::default()
                        },
                    ),
                }),
                children: vec![crate::observe::recognize::facts::Kin {
                    sid: s("k"),
                    title: s("t"),
                    face: SessionFace::of(Life::Live {
                        activity: Some(SessionActivity::Working),
                        host: None,
                    })
                    .housed_in(Some(&crate::wire::SessionContainer::Tmux {
                        terminal: Some(s("t")),
                    })),
                    hidden: crate::history::session_hidden::judge(
                        &crate::history::session_hidden::Facts {
                            hide: Some(crate::history::history_annotations::Hide::On),
                            ..Default::default()
                        },
                    ),
                }],
                quiet_unread: Some(crate::observe::recognize::facts::QuietUnread {
                    text: Words(s("q")),
                    count: 1,
                    kinds: vec![s("k")],
                }),
                started_by_text: Some(Words(s("p"))),
                children_text: Some(Words(s("c"))),
                retry_log: Vec::new(),
            };
            node_of(&f)
        })
        .collect()
}

pub fn read_row() -> Vec<Specimen> {
    vec![node_of(&crate::observe::query::body::ReadRow {
        end: Some(1),
        hash: 1,
        record: Some(serde_json::json!({})),
        cwd: some("/w"),
        // 一格插件附的：此刻只有 translate 一家（`RecordCell` 是闭集，样本取在译那一格）。
        cells: vec![cmd_wire::sessions::record::cells::RecordCell::Translate(
            vec![cmd_wire::translate::TranslateCell {
                id: "r".into(),
                at: cmd_wire::translate::TranslateAt::Prose { b: 0, s: 0 },
                state: cmd_wire::translate::CellState::Pending {
                    note: String::new(),
                },
            }],
        )],
    })]
}

pub fn history_list() -> Vec<Specimen> {
    vec![node_of(&crate::history::history_list::specimen())]
}

pub fn groups_read() -> Vec<Specimen> {
    vec![node_of(&crate::history::groups::specimen())]
}

/// 需手动那一份：先是「答不了」那一态，`answered` ⇒ 经写口配上那一条（`ask` 与 `manualText` 只经两个写口改）。
fn needs(kind: NeedsKind, answered: bool) -> Needs {
    let mut n = Needs::new(
        cmd_wire::sessions::asks::needs::NeedsBase {
            kind,
            tool: some("Bash"),
            call: some("c"),
            what: some("ls"),
            text: Words(s("t")),
            head: Words(s("h")),
            head_code: some("ls"),
            rank: 1,
            waited_ms: Some(1),
            since_ms: Some(1),
        },
        Words(s("m")),
    );
    if answered {
        n.answer_with(
            crate::agents::asks::specimen(),
            Words(s("h")),
            Some(Words(s("p"))),
        );
    }
    n
}

/// 答得了 · 答不了各一份（`ask` 与 `manualText` 互斥）。
pub fn needs_row() -> Vec<Specimen> {
    [true, false].into_iter().map(needs_row_of).collect()
}

fn needs_row_of(answered: bool) -> Specimen {
    node_of(&crate::observe::accounts_query::NeedsRow {
        sid: s("s"),
        label: crate::common::cells::Words("t".into()),
        needs: needs(NeedsKind::Approve, answered),
        hidden: crate::history::session_hidden::judge(&crate::history::session_hidden::Facts {
            hide: Some(crate::history::history_annotations::Hide::On),
            ..Default::default()
        }),
    })
}

pub fn index_row() -> Vec<Specimen> {
    let row = IndexRow {
        o: 0,
        n: 1,
        t: Some(crate::agents::record::RecordClass::Said),
        u: some("u"),
        sc: true,
        dr: crate::agents::record::Draw::Card,
        hu: true,
        ch: 1,
        cj: 1,
        pl: 1,
        cb: 1,
        cl: 1,
        fd: 1,
        x: some("x"),
        ts: some("t"),
    };
    vec![node_of(&row)]
}

/// 名字是起出来的那一形（整行标题带项目）。
fn named() -> crate::wire::NameFace {
    crate::history::search_rules::name_face(&crate::history::search_rules::LabelFacts {
        title: some("t"),
        project_dir: some("/w"),
        ..Default::default()
    })
}

fn added(activity: SessionActivity) -> Frame {
    Frame::SessionAdded(crate::wire::SessionAdded {
        sid: s("s"),
        agent_kind: "agent".to_string(),
        background: true,
        cwd: some("/w"),
        project_dir: some("/w"),
        name: some("n"),
        path: some("/p"),
        face: crate::wire::SessionFace::of(crate::wire::Life::Live {
            activity: Some(activity),
            host: None,
        })
        .under(some("b"))
        .housed_in(Some(&crate::wire::SessionContainer::Tmux {
            terminal: Some(s("t")),
        })),
        name_face: named(),
        hidden: crate::history::session_hidden::judge(&crate::history::session_hidden::Facts {
            hide: Some(crate::history::history_annotations::Hide::On),
            ..Default::default()
        }),
        container: Some(SessionContainer::Tmux {
            terminal: some("tmux-1-1"),
        }),
        pid: 1,
    })
}

const ACTIVITIES: [SessionActivity; 4] = [
    SessionActivity::Working,
    SessionActivity::NeedsYou,
    SessionActivity::Idle,
    SessionActivity::BackgroundWork,
];

/// 上线的那一形：会话三帧写出那一下脸上盖发帧时刻（`FrameExit::stamp_at`），样本照它露出 `face.sentAt`；
/// 本机后端收下别台的这三帧时脸上盖那台的名字（`Received::from_machine`），样本照它露出 `face.machine`。
fn sent(f: Frame) -> crate::wire::WireFrame {
    use crate::wire::stamp::Received as _;
    use crate::wire::FrameExit;
    f.from_machine("far")
        .stamp_at(&crate::common::time::Tz::default(), 2)
}

/// 活会话那张脸上一条请求怎么收的场：watcher 造脸那一下经 `ended` 带上（状态帧带；头一次宣告那一帧同 `needs` 不带，离开那一帧不带）。
fn ask_end() -> Option<cmd_wire::sessions::asks::needs::AskEnd> {
    Some(cmd_wire::sessions::asks::needs::AskEnd {
        id: s("i"),
        said: Words(s("a")),
        stays: true,
    })
}

pub fn session_added() -> Vec<Specimen> {
    ACTIVITIES
        .into_iter()
        .map(|a| node_of(&sent(added(a))))
        .collect()
}

pub fn session_status() -> Vec<Specimen> {
    // 在等人那一张答得了 · 答不了各一份（脸上 `needs` 里 `ask` 与 `manualText` 各露一回）。
    ACTIVITIES
        .into_iter()
        .map(|a| (a, false))
        .chain([(SessionActivity::NeedsYou, true)])
        .map(|(a, answered)| {
            node_of(&sent(Frame::SessionStatus(crate::wire::SessionStatus {
                sid: s("s"),
                face: crate::wire::SessionFace::of(crate::wire::Life::Live {
                    activity: Some(a),
                    host: None,
                })
                .under(some("b"))
                .housed_in(Some(&crate::wire::SessionContainer::Tmux {
                    terminal: Some(s("t")),
                }))
                .saying(Some(crate::wire::StateLine {
                    text: Words(s("t")),
                    clock: Some(crate::observe::recognize::facts::Clock {
                        text: Words(s("t {dur}")),
                        from: 1,
                    }),
                    peek: Some(Words(s("p"))),
                    // 在等人那一张带配上的那一份（脸上 `needs` 那一格；答得了没有从它推）。
                    needs: (a == SessionActivity::NeedsYou)
                        .then(|| needs(NeedsKind::Approve, answered)),
                }))
                .ended(ask_end()),
                name_face: named(),
                path: some("p"),
            })))
        })
        .collect()
}

pub fn session_left() -> Vec<Specimen> {
    // 已结束那一形带上顶替它的那条（`face.life.by` 露得出来）；可重连 · 记录已不在没有这一格。
    [
        (Life::Reconnectable, None),
        (Life::Ended, some("s2")),
        (Life::Gone, None),
    ]
    .into_iter()
    .map(|(l, by)| node_of(&sent(Frame::session_left(s("s"), l, by, some("b")))))
    .collect()
}

/// 格目录的样本（登记处那一行 `products` 指着它）：照线上形写一份每格都填 · 每个列表不空 · 带数据的每一种变体各一项的 JSON，
/// 经 [`crate::faces::cells_catalog::from_wire`] 解成回包类型再走查（解不成 ⇒ 那一份样本报洞，格目录判据红）。
/// `terminals-list` 的成品：tmux 那一行（各端都能打字、两样都做得）＋ 托管那一行（输入在别处、两样都做不了）。
pub fn terminals_list() -> Vec<crate::faces::cells_catalog::Specimen> {
    let term = |host: &str, input: serde_json::Value, can: serde_json::Value| {
        serde_json::json!({"terminal": "t", "host": host, "name": "n", "title": "t", "program": "p", "cwd": "/w",
               "session": {"sid": "s", "agent": "a"}, "started_by": {"client": "c", "mine": true},
               "clients": [{"kind": "terminal-window", "since": 1}], "input": input, "state": "running", "can": can})
    };
    let no = serde_json::json!({"no": "not_yours", "said": "s"});
    vec![crate::faces::cells_catalog::from_wire::<
        cmd_wire::sessions::session::TerminalsList,
    >(serde_json::json!({
        "terminals": [
            term("tmux", serde_json::json!({"kind": "shared"}), serde_json::json!({"input": true, "end": true})),
            term("managed", serde_json::json!({"kind": "held", "holder": {"mine": false, "said": "s"}}),
                 serde_json::json!({"input": no, "end": no}))
        ],
        "complete": true
    }))]
}
