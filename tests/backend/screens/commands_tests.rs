//! 屏那几条命令在这台的本体（不要真 X）：缺工具时开屏当场拒、原话列出缺的、没建出家；对不在的屏回 `no_screen`；
//! 别人持有时动一下回 `held_elsewhere`；没有 xdotool 时打非 Latin-1 的字回 `no_xdotool`；在屏上起程序垫的那一段照写；
//! 回包里只有路径与数。
//! 要在临时目录里摆可执行文件 · 改权限的那几条（与它们的助手）只在 unix 上编（Windows 交叉编译 winchk-backend 不收它们）。

use super::*;
use backend_screens::fake_rfb;
use backend_screens::home::{Facts, Home};

fn sandbox(tag: &str) -> (Own, std::path::PathBuf) {
    let data = test_home::scratch(&format!("c{tag}"));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).unwrap();
    let d = data.to_string_lossy().into_owned();
    let own = Own::issue_with(&move |k| (k == "CCM_DATA_DIR").then(|| d.clone()));
    (own, data)
}

/// 一个临时目录当 PATH，里面放这几样（空的可执行文件）。
#[cfg(unix)]
fn path_with(tag: &str, tools: &[&str]) -> std::path::PathBuf {
    let dir = test_home::scratch(&format!("p{tag}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for t in tools {
        let p = dir.join(t);
        test_home::write_exe(&p, "");
    }
    dir
}

async fn fake_screen(own: &Own, id: &str, bus: &str) -> (Home, fake_rfb::Heard) {
    let home = Home::claim(own, id).unwrap();
    home.write_facts(&Facts {
        id: id.into(),
        display: 997,
        width: fake_rfb::SIDE,
        height: fake_rfb::SIDE,
        pid: std::process::id(),
        bus: bus.into(),
        ..Facts::default()
    })
    .unwrap();
    let heard = fake_rfb::serve(home.sock()).await;
    (home, heard)
}

#[cfg(unix)]
#[test]
fn opening_without_the_tools_is_refused_on_the_spot_and_names_what_is_missing() {
    let (own, data) = sandbox("open");
    let p = path_with("open", &["Xvfb"]);
    let req = ScreenOpenReq {
        machine: cmd_wire::Machine::local(),
        name: Some("o1".into()),
        size: None,
        owner: None,
        android: None,
        operator: None,
    };
    let e = open(&own, &req, 1, Some(p.as_os_str()), &rw_kvm("open")).expect_err("缺工具当场拒");
    assert_eq!(e.code.as_deref(), Some("no_screen_tools"));
    assert!(
        e.said.contains("x11vnc") && e.said.contains("openbox") && !e.said.contains("Xvfb"),
        "原话列出缺的：{}",
        e.said
    );
    assert!(!data.join("screens").join("o1").exists(), "没建出家");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_screen_that_is_not_there_is_no_screen() {
    let (own, _) = sandbox("none");
    assert_eq!(
        close(&own, "nope").unwrap_err().code.as_deref(),
        Some(NO_SCREEN)
    );
    assert_eq!(
        shot(&own, "nope", None).await.unwrap_err().code.as_deref(),
        Some(NO_SCREEN)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn acting_while_someone_else_holds_is_held_elsewhere() {
    let (own, _) = sandbox("held");
    let (_home, heard) = fake_screen(&own, "h1", "").await;
    let human = screens::hold::try_hold(&own, "h1")
        .unwrap()
        .expect("界面那一头带 hold 的那条流接手");
    let click = ScreenAction::Click {
        x: Some(1),
        y: Some(1),
        button: ScreenButton::Left,
        double: false,
    };
    let e = act(&own, "h1", None, &click, None)
        .await
        .expect_err("有人接手不送");
    assert_eq!(e.code.as_deref(), Some("held_elsewhere"));
    assert!(heard.bytes().is_empty());
    assert_eq!(list(&own)[0].held, true, "名单上看得出有人持有");
    drop(human);
    assert_eq!(list(&own)[0].held, false);
}

/// 投句那一下的替身：记下投给谁、投的什么。
#[derive(Default)]
struct Puts(std::sync::Mutex<Vec<(String, String)>>);

impl Puts {
    fn put(&self) -> impl Fn(&str, &str) -> Result<(), Said> + '_ {
        move |sid, line| {
            self.0
                .lock()
                .unwrap()
                .push((sid.to_string(), line.to_string()));
            Ok(())
        }
    }
    fn all(&self) -> Vec<(String, String)> {
        self.0.lock().unwrap().clone()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn giving_a_shot_to_a_screen_without_an_owner_is_no_owner_and_the_shot_stays() {
    let (own, _) = sandbox("noown");
    let (home, _heard) = fake_screen(&own, "g0", "").await;
    let puts = Puts::default();
    let e = give(&own, "g0", None, puts.put())
        .await
        .expect_err("没有主人不投");
    assert_eq!(e.code.as_deref(), Some(NO_OWNER));
    assert!(puts.all().is_empty());
    let shots = crate::platform::fs::Ro::read_dir(home.dir().join(screens::home::SHOTS))
        .unwrap()
        .flatten()
        .count();
    assert_eq!(shots, 1, "截图照落盘");
}

#[tokio::test(flavor = "multi_thread")]
async fn giving_a_shot_puts_a_line_with_its_path_into_the_owner_session() {
    let (own, _) = sandbox("own");
    let (home, _heard) = fake_screen(&own, "g1", "").await;
    let mut f = screens::home::read_facts(home.dir()).unwrap();
    f.owner = "11111111-2222-3333-4444-555555555555".into();
    home.write_facts(&f).unwrap();
    let puts = Puts::default();
    let s = give(&own, "g1", None, puts.put()).await.expect("投了");
    assert!(s.given);
    let all = puts.all();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].0, f.owner);
    assert!(all[0].1.contains(&s.path), "那一句带截图路径：{}", all[0].1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plain_shot_puts_nothing_and_is_not_given() {
    let (own, _) = sandbox("plain");
    let (_home, _heard) = fake_screen(&own, "g2", "").await;
    let s = shot(&own, "g2", None).await.unwrap();
    assert!(!s.given);
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn typing_beyond_latin1_without_xdotool_is_no_xdotool() {
    let (own, _) = sandbox("xdo");
    let (_home, heard) = fake_screen(&own, "x1", "").await;
    let p = path_with("xdo", &[]);
    let e = act(
        &own,
        "x1",
        None,
        &ScreenAction::Type {
            text: "a中".into()
        },
        Some(p.as_os_str()),
    )
    .await
    .expect_err("没有 xdotool");
    assert_eq!(e.code.as_deref(), Some("no_xdotool"));
    assert!(heard.bytes().is_empty(), "整句不打，一个字节没送");
}

#[test]
fn launching_puts_the_screen_in_front_of_the_program() {
    let f = Facts {
        display: 905,
        bus: "unix:path=/x/bus".into(),
        xauth: "/x/xauth".into(),
        ..Facts::default()
    };
    assert_eq!(
        launch_argv(&f, &["gedit".into(), "a.txt".into()]),
        [
            "env",
            "-u",
            "WAYLAND_DISPLAY",
            "DISPLAY=:905",
            "GDK_BACKEND=x11",
            "QT_QPA_PLATFORM=xcb",
            "GTK_MODULES=gail:atk-bridge",
            "ACCESSIBILITY_ENABLED=1",
            "QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1",
            "XAUTHORITY=/x/xauth",
            "DBUS_SESSION_BUS_ADDRESS=unix:path=/x/bus",
            "--",
            "gedit",
            "a.txt"
        ]
    );
    // 屏没起自己的总线 ⇒ 继承来的那一条摘掉。
    let no_bus = Facts {
        display: 905,
        ..Facts::default()
    };
    assert_eq!(
        launch_argv(&no_bus, &["-x=1".into()]),
        [
            "env",
            "-u",
            "WAYLAND_DISPLAY",
            "-u",
            "DBUS_SESSION_BUS_ADDRESS",
            "DISPLAY=:905",
            "GDK_BACKEND=x11",
            "QT_QPA_PLATFORM=xcb",
            "GTK_MODULES=gail:atk-bridge",
            "ACCESSIBILITY_ENABLED=1",
            "QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1",
            "--",
            "-x=1"
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn replies_carry_only_paths_and_numbers() {
    let (own, _) = sandbox("reply");
    let (_home, _heard) = fake_screen(&own, "r1", "").await;
    let s = look(&own, "r1").await.unwrap();
    let v = serde_json::to_value(&s).unwrap();
    let keys: Vec<&str> = v["shot"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        ["given", "height", "path", "width"],
        "截图回包只有路径 · 宽高 · 投没投给主人"
    );
    assert!(std::path::Path::new(&s.shot.path).is_file());
    // 屏没起会话总线 ⇒ 没有控件树，适配落到画布；控件清单是一串字（画布认出的字，可以没有）。
    assert!(s.adapter.starts_with("canvas"), "{}", s.adapter);
    assert!(v["widgets"].is_array());
}

// ───── 录语义的几条：按编号动 · 录制的名单 · 回放 ─────

#[tokio::test(flavor = "multi_thread")]
async fn a_number_from_the_last_look_is_acted_on_at_its_box_center() {
    let (own, data) = sandbox("target");
    let (_home, _heard) = fake_screen(&own, "t1", "").await;
    std::fs::write(
        data.join("screens/t1/hands/look.json"),
        r#"[{"n":1,"rect":[0,0,10,10]},{"n":2,"rect":[100,50,40,20]}]"#,
    )
    .unwrap();
    let click = ScreenAction::Click {
        x: None,
        y: None,
        button: ScreenButton::Left,
        double: false,
    };
    assert_eq!(
        resolve_act(&own, "t1", Some("#2"), &click).unwrap(),
        backend_screens::act::Act::Click {
            x: 120,
            y: 60,
            button: backend_screens::act::Button::Left,
            double: false
        }
    );
    assert_eq!(
        resolve_act(&own, "t1", Some("#9"), &click)
            .unwrap_err()
            .code
            .as_deref(),
        Some("no_target")
    );
    // 既没编号也没坐标 ⇒ bad_args，不默认点左上角；给了坐标就照坐标。
    assert_eq!(
        resolve_act(&own, "t1", None, &click)
            .unwrap_err()
            .code
            .as_deref(),
        Some("bad_args")
    );
    let at = ScreenAction::Click {
        x: Some(5),
        y: Some(6),
        button: ScreenButton::Left,
        double: false,
    };
    assert!(matches!(
        resolve_act(&own, "t1", None, &at).unwrap(),
        backend_screens::act::Act::Click { x: 5, y: 6, .. }
    ));
}

#[tokio::test(flavor = "multi_thread")]
async fn hands_lists_each_recording_and_replay_of_a_missing_one_is_no_hands() {
    let (own, _) = sandbox("hands");
    assert_eq!(
        hands(&own, "nope", None).unwrap_err().code.as_deref(),
        Some("no_screen")
    );
    let (_home, _heard) = fake_screen(&own, "h1", "").await;
    assert!(hands(&own, "h1", None).unwrap().hands.is_empty());
    let mut h = backend_screens::hands::step::Hands {
        screen: "h1".into(),
        n: 1,
        closed: true,
        params: vec![backend_screens::hands::step::Param {
            name: "Note".into(),
            value: "hi".into(),
            step: 1,
        }],
        ..Default::default()
    };
    backend_screens::hands::save(&own, "h1", &mut h, &mut Vec::new()).unwrap();
    let got = hands(&own, "h1", None).unwrap().hands;
    assert_eq!(got.len(), 1);
    assert_eq!(
        (got[0].n, got[0].steps, got[0].params.clone()),
        (1, 0, vec!["Note".to_string()])
    );
    assert!(got[0].sop_path.ends_with("sop.md") && got[0].steps_path.ends_with("steps.json"));
    assert_eq!(got[0].delivered, "");
    let req = ScreenReplayReq {
        machine: cmd_wire::Machine::local(),
        screen: "h1".into(),
        hands: 5,
        params: Default::default(),
        from: None,
        until: None,
    };
    assert_eq!(
        replay(&own, &req).await.unwrap_err().code.as_deref(),
        Some("no_hands")
    );
    let none = ScreenReplayReq {
        screen: "nope".into(),
        ..req.clone()
    };
    assert_eq!(
        replay(&own, &none).await.unwrap_err().code.as_deref(),
        Some("no_screen")
    );
    // 录制里一步都没有 ⇒ 照样做完（0 步）。
    let one = ScreenReplayReq { hands: 1, ..req };
    assert_eq!(
        replay(&own, &one).await.unwrap(),
        ScreenReplayed::Done { steps: 0 }
    );
}

// ───── 安卓（不要真机）：kvm 设备指临时目录里的一份文件；adb 是临时目录里一份 sh ─────

/// 一份可读写的「kvm 设备」（临时文件）。
#[cfg(unix)]
fn rw_kvm(tag: &str) -> std::path::PathBuf {
    let dir = test_home::scratch(&format!("kvm-{tag}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("kvm");
    std::fs::write(&p, b"").unwrap();
    p
}

fn android_open(name: &str) -> ScreenOpenReq {
    ScreenOpenReq {
        machine: cmd_wire::Machine::local(),
        name: Some(name.into()),
        size: None,
        owner: None,
        android: Some(cmd_wire::screens::ScreenAndroid {
            adb: "/x/adb".into(),
            serial: "emulator-5560".into(),
        }),
        operator: None,
    }
}

#[cfg(unix)]
#[test]
fn opening_an_android_screen_where_kvm_is_not_writable_is_no_kvm_and_builds_no_home() {
    let (own, data) = sandbox("kvm");
    let p = path_with("kvm", &["Xvfb", "x11vnc", "openbox"]);
    let ro = rw_kvm("ro");
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o444)).unwrap();
    let e =
        open(&own, &android_open("k1"), 1, Some(p.as_os_str()), &ro).expect_err("kvm 不可写当场拒");
    assert_eq!(e.code.as_deref(), Some("no_kvm"));
    assert!(!data.join("screens").join("k1").exists(), "没建出家");
}

#[test]
fn opening_an_android_screen_hands_adb_and_serial_to_the_screen_process() {
    let args = run_args(&android_open("k2"), "k2").unwrap();
    assert!(args.contains(&"adb=/x/adb".to_string()), "{args:?}");
    assert!(
        args.contains(&"serial=emulator-5560".to_string()),
        "{args:?}"
    );
    let plain = ScreenOpenReq {
        android: None,
        ..android_open("k3")
    };
    let args = run_args(&plain, "k3").unwrap();
    assert!(
        !args
            .iter()
            .any(|a| a.starts_with("adb=") || a.starts_with("serial=")),
        "{args:?}"
    );
}

#[test]
fn an_android_with_a_relative_adb_or_no_serial_is_bad_args() {
    for (adb, serial) in [("adb", "emulator-5560"), ("/x/adb", "")] {
        let req = ScreenOpenReq {
            android: Some(cmd_wire::screens::ScreenAndroid {
                adb: adb.into(),
                serial: serial.into(),
            }),
            ..android_open("k4")
        };
        let e = run_args(&req, "k4").expect_err("拒");
        assert_eq!(e.code.as_deref(), Some("bad_args"), "{adb} · {serial}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn tapping_a_screen_not_registered_as_android_is_not_android() {
    let (own, _) = sandbox("nadr");
    let (_home, _heard) = fake_screen(&own, "n1", "").await;
    let e = android_tap(&own, "n1", 1, 2).await.unwrap_err();
    assert_eq!(e.code.as_deref(), Some("not_android"));
}

/// 一份假 adb：截图吐一个 PNG 头（3×2），控件树吐一个节点，别的什么都不吐。
#[cfg(unix)]
fn shaped_adb(tag: &str) -> backend_screens::home::Android {
    let dir = test_home::scratch(&format!("sadb-{tag}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    png.extend_from_slice(&3u32.to_be_bytes());
    png.extend_from_slice(&2u32.to_be_bytes());
    std::fs::write(dir.join("png"), &png).unwrap();
    std::fs::write(
        dir.join("tree"),
        r#"<hierarchy><node text="ok" resource-id="" class="c" content-desc="" clickable="true" bounds="[1,2][3,4]" /></hierarchy>"#,
    )
    .unwrap();
    let d = dir.display();
    let adb = dir.join("adb");
    test_home::write_exe(
        &adb,
        &format!("#!/bin/sh\ncase \"$4\" in screencap) cat '{d}/png';; uiautomator) cat '{d}/tree';; esac\n"),
    );
    backend_screens::home::Android {
        adb: adb.display().to_string(),
        serial: "emulator-5560".into(),
    }
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn the_four_android_commands_reply_in_their_shapes() {
    let (own, _) = sandbox("ashape");
    let home = Home::claim(&own, "a1").unwrap();
    home.write_facts(&Facts {
        id: "a1".into(),
        display: 996,
        pid: std::process::id(),
        android: Some(shaped_adb("shape")),
        ..Facts::default()
    })
    .unwrap();
    let shot = android_shot(&own, "a1").await.unwrap();
    let v = serde_json::to_value(&shot).unwrap();
    let keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, ["height", "path", "width"]);
    assert_eq!((shot.width, shot.height), (3, 2));
    let tree = android_tree(&own, "a1").await.unwrap();
    assert_eq!(
        serde_json::to_value(&tree).unwrap(),
        serde_json::json!({"nodes": [{"text": "ok", "id": "", "desc": "", "class": "c", "bounds": [1, 2, 3, 4], "clickable": true}]})
    );
    android_tap(&own, "a1", 1, 2).await.unwrap();
    android_type(&own, "a1", "hi").await.unwrap();
}

// ───── screen-act 回效果：比两帧 · 回包形 · 对着假服务 ─────

/// 一块 `w`×`h` 的 BGRA 画面，像素全是 `v`。
fn plain(w: usize, h: usize, v: u8) -> Vec<u8> {
    vec![v; w * h * 4]
}

#[test]
fn two_frames_give_the_box_around_what_changed_or_none() {
    use backend_screens::act::changed_box;
    use backend_screens::look::Region;
    let a = plain(8, 6, 0x40);
    assert_eq!(changed_box(&a, &a, 8, 6), None, "两帧一样 ⇒ 没有框");
    let mut b = a.clone();
    b[(1 * 8 + 2) * 4] = 0; // (2,1)
    b[(4 * 8 + 6) * 4 + 2] = 0; // (6,4)
    assert_eq!(
        changed_box(&a, &b, 8, 6),
        Some(Region {
            x: 2,
            y: 1,
            width: 5,
            height: 4
        }),
        "框正好包住隔开的两个像素"
    );
    assert_eq!(
        changed_box(&plain(4, 4, 0), &a, 8, 6),
        Some(Region {
            x: 0,
            y: 0,
            width: 8,
            height: 6
        }),
        "尺寸不同 ⇒ 整屏一个框"
    );
}

#[test]
fn the_act_reply_always_writes_changed_settled_and_focus() {
    let none = cmd_wire::screens::ScreenActed {
        changed: None,
        settled: true,
        focus: None,
    };
    assert_eq!(
        serde_json::to_string(&none).unwrap(),
        r#"{"changed":null,"settled":true,"focus":null}"#
    );
    let some = cmd_wire::screens::ScreenActed {
        changed: Some(ScreenRegion {
            x: 1,
            y: 2,
            width: 3,
            height: 4,
        }),
        settled: false,
        focus: Some("#3 entry 「Note」 [1,2,3,4] focused".into()),
    };
    assert_eq!(
        serde_json::to_value(&some).unwrap(),
        serde_json::json!({
            "changed": {"x": 1, "y": 2, "width": 3, "height": 4},
            "settled": false,
            "focus": "#3 entry 「Note」 [1,2,3,4] focused"
        })
    );
}

/// 假服务收到的那几条消息（类型 · 整条字节）。
fn heard_messages(heard: &fake_rfb::Heard) -> Vec<(u8, Vec<u8>)> {
    let mut c = backend_screens::attach::Cutter::new();
    let mut hs = b"RFB 003.008\n".to_vec();
    hs.extend_from_slice(&[1, 1]);
    c.feed(&hs).unwrap();
    c.feed(&heard.bytes())
        .unwrap()
        .into_iter()
        .filter_map(|p| match p {
            backend_screens::attach::Piece::Message(t, b) => Some((t, b)),
            backend_screens::attach::Piece::Handshake(_) => None,
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn acting_on_a_still_screen_without_a_tree_says_nothing_changed_and_no_focus() {
    let (own, _) = sandbox("acted");
    let (_home, heard) = fake_screen(&own, "a1", "").await;
    let click = ScreenAction::Click {
        x: Some(1),
        y: Some(2),
        button: ScreenButton::Left,
        double: false,
    };
    let got = act(&own, "a1", None, &click, None).await.expect("动了");
    assert_eq!(got.changed, None, "假服务每帧一样 ⇒ 没变");
    assert!(
        !got.settled,
        "假服务每个画面请求都回一帧 ⇒ 一直有更新，到上限不报错、没稳"
    );
    assert_eq!(got.focus, None, "没有会话总线 ⇒ 没有控件树 ⇒ 没有焦点");
    let msgs = heard_messages(&heard);
    let inputs: Vec<&Vec<u8>> = msgs
        .iter()
        .filter(|(t, _)| matches!(t, 4 | 5 | 6 | 255))
        .map(|(_, b)| b)
        .collect();
    assert_eq!(
        inputs,
        [
            &vec![5u8, 0, 0, 1, 0, 2],
            &vec![5u8, 1, 0, 1, 0, 2],
            &vec![5u8, 0, 0, 1, 0, 2]
        ],
        "输入类消息恰是挪到 · 按下 · 放开"
    );
    let cursor_shape = (-239i32).to_be_bytes();
    assert!(
        msgs.iter()
            .filter(|(t, _)| *t == 2)
            .any(|(_, b)| b[4..].chunks(4).any(|e| e == cursor_shape)),
        "设编码那一条里带光标形"
    );
}

/// 一个照脚本回帧的 RFB 服务：握手同假服务，第 k 个画面请求回 `script[k]`（用完了不回）。
async fn scripted_rfb(sock: &std::path::Path, script: Vec<Vec<u8>>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = own_chan::bind(sock).unwrap();
    tokio::spawn(async move {
        let Ok(own_chan::Accepted::Ours(mut s)) = listener.accept().await else {
            return;
        };
        let side = fake_rfb::SIDE;
        let mut script = script.into_iter();
        let go = async {
            s.write_all(b"RFB 003.008\n").await?;
            let mut v = [0u8; 12];
            s.read_exact(&mut v).await?;
            s.write_all(&[1, 1]).await?;
            let mut one = [0u8; 1];
            s.read_exact(&mut one).await?;
            s.write_all(&0u32.to_be_bytes()).await?;
            s.read_exact(&mut one).await?;
            let mut init = Vec::new();
            init.extend_from_slice(&side.to_be_bytes());
            init.extend_from_slice(&side.to_be_bytes());
            init.extend_from_slice(&[32, 24, 0, 1, 0, 255, 0, 255, 0, 255, 16, 8, 0, 0, 0, 0]);
            init.extend_from_slice(&4u32.to_be_bytes());
            init.extend_from_slice(b"fake");
            s.write_all(&init).await?;
            let mut cutter = backend_screens::attach::Cutter::new();
            let mut hs = b"RFB 003.008\n".to_vec();
            hs.extend_from_slice(&[1, 1]);
            cutter.feed(&hs).unwrap();
            let mut buf = vec![0u8; 4096];
            loop {
                let n = s.read(&mut buf).await?;
                if n == 0 {
                    return Ok::<(), std::io::Error>(());
                }
                for p in cutter.feed(&buf[..n]).unwrap_or_default() {
                    if let backend_screens::attach::Piece::Message(3, _) = p {
                        if let Some(reply) = script.next() {
                            s.write_all(&reply).await?;
                        }
                    }
                }
            }
        };
        drop(go.await);
    });
}

/// 一次画面更新，只一块：`x,y,w,h` · 编码 · 那一块的字节。
fn one_rect(x: u16, y: u16, w: u16, h: u16, enc: i32, body: &[u8]) -> Vec<u8> {
    let mut f = vec![0u8, 0];
    f.extend_from_slice(&1u16.to_be_bytes());
    for v in [x, y, w, h] {
        f.extend_from_slice(&v.to_be_bytes());
    }
    f.extend_from_slice(&enc.to_be_bytes());
    f.extend_from_slice(body);
    f
}

#[tokio::test(flavor = "multi_thread")]
async fn an_update_carrying_only_the_cursor_shape_does_not_swallow_the_next_change() {
    let dir = test_home::scratch("ccursor-only");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let sock = dir.join("vnc.sock");
    // 建连那一整屏 · 只带光标形（1×1：一个像素 ＋ 一字节掩码）的一次更新 · 一个像素真变了的一次更新。
    let script = vec![
        fake_rfb::frame(),
        one_rect(0, 0, 1, 1, -239, &[0, 0, 0, 0, 0x80]),
        one_rect(1, 1, 1, 1, 0, &[0, 0, 0, 0]),
    ];
    scripted_rfb(&sock, script).await;
    let mut rfb = backend_screens::rfb::Rfb::connect(&sock)
        .await
        .expect("连上");
    let got = tokio::time::timeout(guard_core::wall::CEILING, rfb.next_change())
        .await
        .expect("光标形那一次更新之后照样收得到画面的变化，不卡住")
        .expect("收到");
    assert_eq!(got, 1, "那一个像素");
    rfb.close().await;
}
