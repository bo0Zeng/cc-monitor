//! 收流的入口（`stream::flow`）：一对 Unix 套接字，后端那一端读一行、分档（`wire::listen::admit`），分到流 ⇒ 交 `flow::serve`；
//! 查看器这一端写一行、读回话。屏是沙箱里的一个家 ＋ 一个替身 VNC 口（先说版本行、之后回显）。
//!
//! | 性质 | 判据 |
//! |---|---|
//! | 流那一行分到流那一档 | [`a_flow_line_is_admitted_as_a_flow`] |
//! | `opened` 之后是原样字节，两向都到 | [`the_entry_opens_a_screen_view_and_then_carries_the_bytes_as_they_are`] |
//! | 屏不在 · op 不认 · 入参不对 · 有人持有 ⇒ `refused` 带那一码与那一句 | [`the_entry_refuses_with_the_code_of_what_went_wrong`] |

// 一对 Unix 套接字 ＋ 屏的家（屏只在 unix 上有）：Windows 上整份不编。
#![cfg(unix)]

use crate::platform::fs::Own;
use cmd_wire::attach::{FlowLine, FlowReply, Yes};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};

fn sandbox(tag: &str) -> Own {
    let data = test_home::scratch(&format!("flow{tag}"));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).unwrap();
    let d = data.to_string_lossy().into_owned();
    let home = test_home::sandbox_root()
        .join("home")
        .to_string_lossy()
        .into_owned();
    Own::issue_with(&move |k| match k {
        "CCM_DATA_DIR" => Some(d.clone()),
        "HOME" => Some(home.clone()),
        _ => None,
    })
}

/// 沙箱里的一块屏：家 ＋ 事实 ＋ 它的 `vnc.sock` 上一个替身 VNC 口（每条连接先说版本行，之后回显收到的）。
async fn fake_screen(own: &Own, id: &str) -> backend_screens::home::Home {
    let home = backend_screens::home::Home::claim(own, id).unwrap();
    home.write_facts(&backend_screens::home::Facts {
        id: id.into(),
        display: 997,
        width: 4,
        height: 4,
        pid: std::process::id(),
        ..Default::default()
    })
    .unwrap();
    let listener = tokio::net::UnixListener::bind(home.sock()).unwrap();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = listener.accept().await {
            tokio::spawn(async move {
                if s.write_all(b"RFB 003.008\n").await.is_err() {
                    return;
                }
                let mut buf = [0u8; 256];
                while let Ok(n) = s.read(&mut buf).await {
                    if n == 0 || s.write_all(&buf[..n]).await.is_err() {
                        return;
                    }
                }
            });
        }
    });
    home
}

/// 查看器那一头：写流那一行、读回话；交回回话与那条连接（带缓冲：回话之后的字节照读）。
async fn ask(
    own: &Own,
    op: &str,
    args: serde_json::Value,
) -> (FlowReply, tokio::io::BufReader<tokio::net::UnixStream>) {
    let (ours, theirs) = tokio::net::UnixStream::pair().unwrap();
    let own2 = own.clone();
    tokio::spawn(async move {
        let (r, w) = theirs.into_split();
        let mut r = tokio::io::BufReader::new(r);
        let mut line = String::new();
        r.read_line(&mut line).await.unwrap();
        match crate::wire::listen::admit(&line, "test-build") {
            crate::wire::listen::Admit::Flow(flow) => super::serve(flow, r, w, own2).await,
            other => panic!("流那一行没分到流那一档：{other:?}"),
        }
    });
    let line = FlowLine {
        flow: Yes,
        origin: cmd_wire::Machine::local(),
        op: op.to_string(),
        args,
    }
    .line();
    let mut ours = tokio::io::BufReader::new(ours);
    ours.get_mut().write_all(line.as_bytes()).await.unwrap();
    let mut reply = String::new();
    tokio::time::timeout(guard_core::wall::CEILING, ours.read_line(&mut reply))
        .await
        .expect("兜底上限内回话")
        .unwrap();
    let reply = FlowReply::of(&reply).unwrap_or_else(|| panic!("回话认不出：{reply:?}"));
    // 开成之后屏那头的字节可能跟着回话一起到：交回带缓冲的那一头，接着读不丢。
    (reply, ours)
}

fn refused(r: &FlowReply) -> &cmd_wire::failed::Failed {
    match r {
        FlowReply::Refused(f) => f,
        FlowReply::Opened => panic!("该拒却开成了"),
    }
}

fn view(id: &str, hold: bool) -> serde_json::Value {
    serde_json::json!({ "screen": id, "hold": hold })
}

#[test]
fn a_flow_line_is_admitted_as_a_flow() {
    let line = FlowLine {
        flow: Yes,
        origin: cmd_wire::Machine::named("devbox"),
        op: "screen-view".into(),
        args: view("s1", false),
    };
    assert_eq!(
        FlowLine::line(&line),
        format!("{}\n", serde_json::to_string(&line).unwrap())
    );
    assert_eq!(
        crate::wire::listen::admit(&line.line(), "test-build"),
        crate::wire::listen::Admit::Flow(line.clone()),
        "流那一行分到流那一档、原样"
    );
    assert_eq!(
        crate::wire::listen::admit("{\"flow\":true}", "test-build"),
        crate::wire::listen::Admit::Refuse(cmd_wire::attach::REFUSE_MALFORMED),
        "缺格的流那一行照旧拒"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_entry_opens_a_screen_view_and_then_carries_the_bytes_as_they_are() {
    let own = sandbox("open");
    let _home = fake_screen(&own, "e1").await;
    let (reply, mut sock) = ask(&own, "screen-view", view("e1", false)).await;
    assert_eq!(reply, FlowReply::Opened);
    let mut first = [0u8; 12];
    sock.read_exact(&mut first).await.unwrap();
    assert_eq!(&first, b"RFB 003.008\n", "屏先说的那一句原样到");
    sock.write_all(b"RFB 003.008\n").await.unwrap();
    let mut echo = [0u8; 12];
    tokio::time::timeout(guard_core::wall::CEILING, sock.read_exact(&mut echo))
        .await
        .expect("兜底上限内回显")
        .unwrap();
    assert_eq!(&echo, b"RFB 003.008\n", "查看器写的到了屏那头");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_entry_refuses_with_the_code_of_what_went_wrong() {
    let own = sandbox("refuse");
    let _home = fake_screen(&own, "r1").await;
    let (reply, _) = ask(&own, "screen-view", view("nope", false)).await;
    assert_eq!(refused(&reply).code, "no_screen");
    assert!(!refused(&reply).said.is_empty(), "拒的那一句不空");
    let (reply, _) = ask(&own, "screen-nope", view("r1", false)).await;
    assert_eq!(refused(&reply).code, cmd_wire::UNKNOWN_COMMAND);
    let (reply, _) = ask(
        &own,
        "screen-view",
        serde_json::json!({ "screen": "r1", "x": 1 }),
    )
    .await;
    assert_eq!(refused(&reply).code, "bad_args");
    let _human = backend_screens::hold::Gate::holder(&own, "r1")
        .unwrap()
        .expect("人先接手");
    let (reply, _) = ask(&own, "screen-view", view("r1", true)).await;
    assert_eq!(refused(&reply).code, "held_elsewhere");
}
