//! 接手门与切法：对着假 RFB 服务（`fake_rfb`），不要真 X。
//! 切法表里每种消息切出来与原样逐字节相等、表外的断开；别人持有时 attach 那一条的四类输入整条丢；持有者照过；
//! 持有者放锁之后又过得去；别人持有时 agent 的点击回 `held_elsewhere`、服务那头一个字节没收到；截图照常。

use crate::attach::{pump, Cutter, Piece, Uncut};
use crate::fake_rfb;
use crate::hold::Gate;
use crate::home::{Facts, Home};
use crate::platform::fs::Own;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// 沙箱数据目录与只认它的 `Own`。
pub(crate) fn sandbox(tag: &str) -> (Own, std::path::PathBuf) {
    let data = test_home::scratch(&format!("s{tag}"));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).expect("建沙箱数据目录");
    let d = data.to_string_lossy().into_owned();
    let home = test_home::sandbox_root()
        .join("home")
        .to_string_lossy()
        .into_owned();
    let own = Own::issue_with(&move |k| match k {
        "CCM_DATA_DIR" => Some(d.clone()),
        "HOME" => Some(home.clone()),
        _ => None,
    });
    (own, data)
}

/// 一块假屏：占家、写事实、在 `vnc.sock` 上起假服务。
pub(crate) async fn fake_screen(own: &Own, id: &str) -> (Home, fake_rfb::Heard) {
    let home = Home::claim(own, id).expect("占家");
    home.write_facts(&Facts {
        id: id.into(),
        display: 999,
        width: fake_rfb::SIDE,
        height: fake_rfb::SIDE,
        pid: std::process::id(),
        ..Facts::default()
    })
    .expect("写事实");
    let heard = fake_rfb::serve(home.sock()).await;
    (home, heard)
}

/// 客户端握手那三段。
fn handshake() -> Vec<u8> {
    let mut v = b"RFB 003.008\n".to_vec();
    v.extend_from_slice(&[1, 1]);
    v
}

/// 表里每一种消息各一条（类型号 · 原样字节）。
fn one_of_each() -> Vec<(u8, Vec<u8>)> {
    let mut enc = vec![2, 0, 0, 2];
    enc.extend_from_slice(&0i32.to_be_bytes());
    enc.extend_from_slice(&1i32.to_be_bytes());
    let mut cut = vec![6, 0, 0, 0];
    cut.extend_from_slice(&3u32.to_be_bytes());
    cut.extend_from_slice(b"abc");
    let mut fence = vec![248, 0, 0, 0, 0, 0, 0, 0, 2];
    fence.extend_from_slice(b"xy");
    let mut resize = vec![251, 0, 0, 4, 0, 4, 1, 0];
    resize.extend(std::iter::repeat_n(0u8, 16));
    vec![
        (0, [vec![0], vec![0; 19]].concat()),
        (2, enc),
        (3, vec![3, 0, 0, 0, 0, 0, 0, 4, 0, 4]),
        (4, vec![4, 1, 0, 0, 0, 0, 0, 0x61]),
        (5, vec![5, 1, 0, 1, 0, 1]),
        (6, cut),
        (150, vec![150, 1, 0, 0, 0, 0, 0, 4, 0, 4]),
        (248, fence),
        (251, resize),
        (255, vec![255, 0, 0, 1, 0, 0, 0, 0x61, 0, 0, 0, 30]),
    ]
}

#[test]
fn every_listed_message_is_cut_whole_and_byte_for_byte() {
    let mut c = Cutter::new();
    let hs = c.feed(&handshake()).expect("握手切得开");
    assert_eq!(hs.len(), 3, "版本 · 安全类型 · ClientInit 三段");
    let all: Vec<u8> = one_of_each().iter().flat_map(|(_, b)| b.clone()).collect();
    // 一个字节一个字节地喂：长度那几格没到时不许切。
    let mut got = Vec::new();
    for b in &all {
        got.extend(c.feed(std::slice::from_ref(b)).expect("表里的都切得开"));
    }
    let want: Vec<Piece> = one_of_each()
        .into_iter()
        .map(|(t, b)| Piece::Message(t, b))
        .collect();
    assert_eq!(got, want);
}

#[test]
fn a_type_outside_the_table_cannot_be_cut() {
    let mut c = Cutter::new();
    c.feed(&handshake()).unwrap();
    assert_eq!(c.feed(&[7, 0, 0]), Err(Uncut::UnknownType(7)));
    let mut c = Cutter::new();
    c.feed(b"RFB 003.008\n").unwrap();
    assert_eq!(c.feed(&[2]), Err(Uncut::Security(2)), "只认安全类型 None");
}

/// 经 `pump` 发一串（握手 ＋ 每种各一条 ＋ 末尾一条画面请求当哨兵），等服务那头收到 `want` 那么多条再加哨兵，
/// 交回它见到的类型（哨兵去掉）。同一条连接按先后：门要是多放了什么，会排在哨兵前面、把条数顶满，断言照样看得到。
async fn through(
    own: &Own,
    id: &str,
    gate: &Gate,
    heard: &fake_rfb::Heard,
    want: usize,
) -> Vec<u8> {
    let (mut client, far) = tokio::io::duplex(1 << 20);
    let server = own_chan::connect(&crate::home::sock_of(own, id).unwrap())
        .await
        .unwrap();
    let (r, w) = tokio::io::split(far);
    let before = heard.types().len();
    let mut msgs = handshake();
    for (_, b) in one_of_each() {
        msgs.extend(b);
    }
    msgs.extend_from_slice(&[3, 0, 0, 0, 0, 0, 0, 4, 0, 4]);
    client.write_all(&msgs).await.unwrap();
    let got = tokio::select! {
        r = pump(r, w, server, gate) => panic!("没收齐就收了：{r:?}"),
        t = heard.wait_types(before + want + 1) => t,
    };
    drop(client);
    let mut seen = got[before..].to_vec();
    assert_eq!(seen.pop(), Some(3), "末尾是哨兵");
    seen
}

#[tokio::test(flavor = "multi_thread")]
async fn while_someone_else_holds_the_four_input_kinds_are_dropped_and_the_rest_pass() {
    let (own, _) = sandbox("gate");
    let (_home, heard) = fake_screen(&own, "g1").await;
    let human = Gate::holder(&own, "g1").unwrap().expect("人先接手");
    let agent = Gate::viewer(&own, "g1");
    assert_eq!(
        through(&own, "g1", &agent, &heard, 6).await,
        vec![0, 2, 3, 150, 248, 251]
    );
    // 持有者那一条照常全过。
    assert_eq!(
        through(&own, "g1", &human, &heard, 10).await,
        vec![0, 2, 3, 4, 5, 6, 150, 248, 251, 255]
    );
    // 交回之后别的那一条也过得去。
    drop(human);
    released(&own, "g1").await;
    assert_eq!(
        through(&own, "g1", &agent, &heard, 10).await,
        vec![0, 2, 3, 4, 5, 6, 150, 248, 251, 255]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_outside_the_table_ends_the_pump() {
    let (own, _) = sandbox("uncut");
    let (_home, _heard) = fake_screen(&own, "u1").await;
    let (mut client, far) = tokio::io::duplex(1 << 16);
    let server = own_chan::connect(&crate::home::sock_of(&own, "u1").unwrap())
        .await
        .unwrap();
    let (r, w) = tokio::io::split(far);
    let mut msgs = handshake();
    msgs.extend_from_slice(&[9, 9, 9]);
    client.write_all(&msgs).await.unwrap();
    let gate = Gate::viewer(&own, "u1");
    let ended = tokio::time::timeout(guard_core::wall::CEILING, pump(r, w, server, &gate))
        .await
        .expect("切不开就收，不挂着");
    assert!(ended.is_err(), "切不开交回那一句：{ended:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_agent_is_refused_while_held_and_not_one_byte_reaches_the_screen_but_looking_still_works(
) {
    let (own, _) = sandbox("act");
    let (_home, heard) = fake_screen(&own, "a1").await;
    let human = Gate::holder(&own, "a1").unwrap().expect("人先接手");
    let click = crate::act::Act::Click {
        x: 1,
        y: 1,
        button: crate::act::Button::Left,
        double: false,
    };
    let refused = crate::act::act(&own, "a1", &click)
        .await
        .expect_err("别人持有时不许动");
    assert_eq!(refused.code.as_deref(), Some("held_elsewhere"));
    assert!(
        heard.bytes().is_empty(),
        "一个字节都不送：{:?}",
        heard.bytes()
    );
    let shot = crate::look::shot(&own, "a1", None)
        .await
        .expect("看不受影响");
    assert_eq!((shot.width, shot.height), (fake_rfb::SIDE, fake_rfb::SIDE));
    assert!(
        std::path::Path::new(&shot.path).is_file(),
        "截图落成文件：{}",
        shot.path
    );
    // 交回之后 agent 能动：服务那头收到指针。
    drop(human);
    released(&own, "a1").await;
    crate::act::act(&own, "a1", &click)
        .await
        .expect("交回之后能动");
    assert!(heard.types().contains(&5), "收到指针：{:?}", heard.types());
}

#[tokio::test(flavor = "multi_thread")]
async fn taking_and_dropping_a_hold_rewrites_the_mark_in_the_home_so_a_watcher_hears_it() {
    let (own, _) = sandbox("mark");
    let (home, _heard) = fake_screen(&own, "m1").await;
    let mark = home.dir().join(crate::home::HOLD).join(crate::hold::MARK);
    let _ = std::fs::remove_file(&mark);
    let held = crate::hold::try_hold(&own, "m1")
        .unwrap()
        .expect("没人持有时拿得到");
    assert!(mark.exists(), "拿到持有那一下写了家里那一份记号");
    std::fs::remove_file(&mark).unwrap();
    drop(held);
    assert!(mark.exists(), "放掉持有那一下又写了一次");
    released(&own, "m1").await;
}

/// 等到这块屏的持有锁真放了（试拿得到、当场放）。同一个测试进程里别的判据在起子进程：起的那一瞬子进程抄走本进程全部描述符，
/// 到它 exec 才关（`O_CLOEXEC`），这一段里锁还算攥着；机器忙时这一段能拖好几毫秒，所以「放了」等的是条件，不是放下那一刻。
async fn released(own: &Own, id: &str) {
    for _ in guard_core::wall::rounds() {
        if matches!(crate::hold::try_hold(own, id), Ok(Some(_))) {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    }
    panic!("兜底上限内 {id} 的持有锁没放");
}

#[test]
fn a_negative_cut_text_length_is_the_extended_form_and_its_absolute_value_counts() {
    let mut c = Cutter::new();
    c.feed(&handshake()).unwrap();
    let mut msg = vec![6, 0, 0, 0];
    msg.extend_from_slice(&(-4i32).to_be_bytes());
    msg.extend_from_slice(b"wxyz");
    assert_eq!(c.feed(&msg).unwrap(), vec![Piece::Message(6, msg.clone())]);
    let mut huge = vec![6, 0, 0, 0];
    huge.extend_from_slice(&i32::MIN.to_be_bytes());
    assert!(
        matches!(c.feed(&huge), Err(Uncut::TooLong(_))),
        "超上限的不攒"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn while_held_elsewhere_a_key_release_still_passes_so_no_key_sticks() {
    let (own, _) = sandbox("keyup");
    let (_home, _heard) = fake_screen(&own, "k1").await;
    let _human = Gate::holder(&own, "k1").unwrap().expect("人先接手");
    let agent = Gate::viewer(&own, "k1");
    assert!(!agent.pass(&[4, 1, 0, 0, 0, 0, 0, 0x61]), "按下被挡");
    assert!(agent.pass(&[4, 0, 0, 0, 0, 0, 0, 0x61]), "松开放过");
    assert!(!agent.pass(&[5, 1, 0, 1, 0, 1]), "指针被挡");
}
