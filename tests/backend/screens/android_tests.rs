//! 安卓本体（不要模拟器）：对着假 adb（`fake_adb`）。

use crate::android;
use crate::hold_tests::sandbox;
use crate::home::{Android, Facts, Home};
use crate::platform::fs::Own;
use std::path::Path;

use crate::fake_adb::{self, heard, SERIAL};

fn words(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

/// 占一块屏的家、写好事实（带不带安卓照给的）。
fn screen(own: &Own, id: &str, android: Option<Android>) -> Home {
    let home = Home::claim(own, id).expect("占家");
    home.write_facts(&Facts {
        id: id.into(),
        display: 999,
        width: 64,
        height: 64,
        pid: std::process::id(),
        android,
        ..Facts::default()
    })
    .expect("写事实");
    home
}

/// 一张 3×2 的 PNG。
fn png_3x2() -> Vec<u8> {
    let mut v = Vec::new();
    {
        let mut e = png::Encoder::new(&mut v, 3, 2);
        e.set_color(png::ColorType::Rgb);
        e.set_depth(png::BitDepth::Eight);
        e.write_header()
            .unwrap()
            .write_image_data(&[7u8; 18])
            .unwrap();
    }
    v
}

#[tokio::test]
async fn shot_runs_screencap_on_the_registered_serial_and_keeps_the_png_in_shots() {
    let (own, _data) = sandbox("and-shot");
    let (dir, a) = fake_adb::make("shot");
    let png = png_3x2();
    std::fs::write(dir.join("out"), &png).unwrap();
    let _home = screen(&own, "a1", Some(a));
    let shot = android::shot(&own, "a1").await.expect("截图");
    assert_eq!(
        heard(&dir).unwrap(),
        words(&["-s", SERIAL, "exec-out", "screencap", "-p"])
    );
    assert_eq!((shot.width, shot.height), (3, 2));
    let shots = crate::home::shots_of(&own, "a1").unwrap();
    assert!(
        Path::new(&shot.path).starts_with(shots.as_path()),
        "{}",
        shot.path
    );
    assert_eq!(std::fs::read(&shot.path).unwrap(), png);
}

#[tokio::test]
async fn shot_that_is_not_a_png_is_adb_failed() {
    let (own, _data) = sandbox("and-notpng");
    let (dir, a) = fake_adb::make("notpng");
    std::fs::write(dir.join("out"), b"error: device offline").unwrap();
    let _home = screen(&own, "a1", Some(a));
    let e = android::shot(&own, "a1").await.unwrap_err();
    assert_eq!(e.code.as_deref(), Some(android::ADB_FAILED));
    assert!(e.said.contains("21"), "带吐出的字节数：{}", e.said);
}

#[tokio::test]
async fn an_adb_that_is_not_there_is_adb_failed() {
    let (own, _data) = sandbox("and-noadb");
    let (dir, mut a) = fake_adb::make("noadb");
    a.adb = dir.join("gone").display().to_string();
    let _home = screen(&own, "a1", Some(a));
    let e = android::tap(&own, "a1", 1, 2).await.unwrap_err();
    assert_eq!(e.code.as_deref(), Some(android::ADB_FAILED));
}

#[tokio::test]
async fn tap_sends_input_tap_with_the_two_numbers() {
    let (own, _data) = sandbox("and-tap");
    let (dir, a) = fake_adb::make("tap");
    let _home = screen(&own, "a1", Some(a));
    android::tap(&own, "a1", 12, 34).await.expect("点");
    assert_eq!(
        heard(&dir).unwrap(),
        words(&["-s", SERIAL, "shell", "input", "tap", "12", "34"])
    );
}

#[tokio::test]
async fn typing_escapes_for_the_device_shell_and_refuses_non_ascii_without_calling_adb() {
    let (own, _data) = sandbox("and-type");
    let (dir, a) = fake_adb::make("type");
    let _home = screen(&own, "a1", Some(a));
    android::type_text(&own, "a1", "a b&c").await.expect("打");
    assert_eq!(
        heard(&dir).unwrap(),
        words(&["-s", SERIAL, "shell", "input", "text", "a%sb\\&c"])
    );
    std::fs::remove_file(dir.join("args")).unwrap();
    let e = android::type_text(&own, "a1", "你好").await.unwrap_err();
    assert_eq!(e.code.as_deref(), Some("bad_args"));
    assert_eq!(heard(&dir), None, "打不了的字不调 adb");
}

#[tokio::test]
async fn tap_and_type_wait_for_nobody_else_holding_but_a_shot_does_not() {
    let (own, _data) = sandbox("and-held");
    let (dir, a) = fake_adb::make("held");
    std::fs::write(dir.join("out"), png_3x2()).unwrap();
    let _home = screen(&own, "a1", Some(a));
    let _held = crate::hold::try_hold(&own, "a1")
        .unwrap()
        .expect("别人持有");
    let e = android::tap(&own, "a1", 1, 2).await.unwrap_err();
    assert_eq!(e.code.as_deref(), Some("held_elsewhere"));
    let e = android::type_text(&own, "a1", "x").await.unwrap_err();
    assert_eq!(e.code.as_deref(), Some("held_elsewhere"));
    assert_eq!(heard(&dir), None, "持有着就不调 adb");
    android::shot(&own, "a1").await.expect("截图不拦");
    std::fs::write(dir.join("out"), TREE).unwrap();
    std::fs::remove_file(dir.join("args")).unwrap();
    assert_eq!(
        android::tree(&own, "a1").await.expect("控件树不拦"),
        tree_want()
    );
    assert!(heard(&dir).is_some(), "控件树那一趟调了 adb");
}

#[test]
fn type_arg_keeps_plain_and_escapes_the_rest() {
    assert_eq!(
        android::type_arg("Ab9.,-_/:@+="),
        Some("Ab9.,-_/:@+=".into())
    );
    assert_eq!(
        android::type_arg("'\"$;()|<>*?"),
        Some("\\'\\\"\\$\\;\\(\\)\\|\\<\\>\\*\\?".into())
    );
    assert_eq!(android::type_arg("tab\there"), None);
    assert_eq!(android::type_arg("é"), None);
    // `input text` 自己把 `%s` 换成空格：字面的 `%s` 打不出来 ⇒ 不收；空的一段也不收。
    assert_eq!(android::type_arg("100%sure"), None);
    assert_eq!(android::type_arg("50%"), Some("50\\%".into()));
    assert_eq!(android::type_arg(""), None);
}

#[test]
fn an_attribute_name_inside_another_value_is_not_read_as_that_attribute() {
    let xml = r#"<hierarchy><node text="x clickable=" resource-id="" class="c" content-desc="" bounds="[1,2][3,4]" clickable="false" /><node text="y bounds=" class="d" content-desc="&#X41;" clickable="true" bounds="[5,6][7,8]" /></hierarchy>"#;
    let got = android::parse_tree(xml);
    assert_eq!(
        got,
        vec![
            node("x clickable=", "", "", "c", [1, 2, 3, 4], false),
            node("y bounds=", "", "A", "d", [5, 6, 7, 8], true),
        ]
    );
}

/// 造的一份控件树（不是真设备吐的）：五个节点，第五个四样都没有。
const TREE: &str = r#"<?xml version='1.0' encoding='UTF-8' standalone='yes' ?><hierarchy rotation="0"><node index="0" text="Tom &amp; Jerry" resource-id="" class="android.widget.TextView" package="p" content-desc="" checkable="false" clickable="false" bounds="[0,0][100,50]" /><node index="1" text="" resource-id="p:id/only_id" class="android.view.View" content-desc="" clickable="false" bounds="[0,50][100,60]"><node index="0" hint-text="hint" text="" resource-id="" class="android.widget.ImageView" content-desc="a &lt;b&gt; &quot;q&quot; &apos;s&apos; &#65;&#x42;" clickable="false" bounds="[1,2][3,4]" /></node><node index="2" text="" resource-id="" class="android.widget.Button" content-desc="" clickable="true" bounds="[10,20][30,40]" /><node index="3" text="" resource-id="" class="android.widget.FrameLayout" content-desc="" clickable="false" bounds="[0,0][1080,2400]" /></hierarchy>UI hierchary dumped to: /dev/tty"#;

fn node(
    text: &str,
    id: &str,
    desc: &str,
    class: &str,
    b: [i32; 4],
    clickable: bool,
) -> android::Node {
    android::Node {
        text: text.into(),
        id: id.into(),
        desc: desc.into(),
        class: class.into(),
        bounds: b,
        clickable,
    }
}

fn tree_want() -> Vec<android::Node> {
    vec![
        node(
            "Tom & Jerry",
            "",
            "",
            "android.widget.TextView",
            [0, 0, 100, 50],
            false,
        ),
        node(
            "",
            "p:id/only_id",
            "",
            "android.view.View",
            [0, 50, 100, 60],
            false,
        ),
        node(
            "",
            "",
            "a <b> \"q\" 's' AB",
            "android.widget.ImageView",
            [1, 2, 3, 4],
            false,
        ),
        node("", "", "", "android.widget.Button", [10, 20, 30, 40], true),
    ]
}

#[test]
fn parse_tree_keeps_nodes_with_text_id_desc_or_click_and_unescapes() {
    assert_eq!(android::parse_tree(TREE), tree_want());
}

#[tokio::test]
async fn tree_dumps_to_tty_on_the_registered_serial() {
    let (own, _data) = sandbox("and-tree");
    let (dir, a) = fake_adb::make("tree");
    std::fs::write(dir.join("out"), TREE).unwrap();
    let _home = screen(&own, "a1", Some(a));
    let nodes = android::tree(&own, "a1").await.expect("控件树");
    assert_eq!(
        heard(&dir).unwrap(),
        words(&["-s", SERIAL, "exec-out", "uiautomator", "dump", "/dev/tty"])
    );
    assert_eq!(nodes, tree_want());
}

#[tokio::test]
async fn a_dump_without_a_hierarchy_is_adb_failed_with_what_it_said() {
    let (own, _data) = sandbox("and-nohier");
    let (dir, a) = fake_adb::make("nohier");
    std::fs::write(
        dir.join("out"),
        "ERROR: null root node returned by UiTestAutomationBridge.\n",
    )
    .unwrap();
    let _home = screen(&own, "a1", Some(a));
    let e = android::tree(&own, "a1").await.unwrap_err();
    assert_eq!(e.code.as_deref(), Some(android::ADB_FAILED));
    assert_eq!(
        e.raw.as_deref(),
        Some("ERROR: null root node returned by UiTestAutomationBridge.")
    );
}

#[tokio::test]
async fn adb_exiting_non_zero_is_adb_failed_with_its_stderr() {
    let (own, _data) = sandbox("and-fail");
    let (dir, a) = fake_adb::make("fail");
    std::fs::write(dir.join("rc"), "1").unwrap();
    std::fs::write(dir.join("err"), "error: device 'emulator-5560' not found").unwrap();
    let _home = screen(&own, "a1", Some(a));
    let e = android::tap(&own, "a1", 1, 2).await.unwrap_err();
    assert_eq!(e.code.as_deref(), Some(android::ADB_FAILED));
    assert_eq!(
        e.raw.as_deref(),
        Some("error: device 'emulator-5560' not found")
    );
}

#[test]
fn adb_past_its_deadline_is_timed_out() {
    let (dir, a) = fake_adb::make("nap");
    std::fs::write(dir.join("nap"), "5").unwrap();
    let e = android::adb_blocking(&a, &words(&["shell", "true"]), 200).unwrap_err();
    assert_eq!(e.code.as_deref(), Some("timed_out"));
}

#[tokio::test]
async fn a_screen_without_android_is_not_android_and_a_missing_screen_is_no_screen() {
    let (own, _data) = sandbox("and-none");
    let _home = screen(&own, "plain", None);
    let e = android::tap(&own, "plain", 1, 2).await.unwrap_err();
    assert_eq!(e.code.as_deref(), Some(android::NOT_ANDROID));
    let e = android::tree(&own, "gone").await.unwrap_err();
    assert_eq!(e.code.as_deref(), Some("no_screen"));
}

#[test]
fn kvm_ok_is_whether_the_device_opens_read_write() {
    let dir = test_home::scratch("kvm");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let rw = dir.join("rw");
    std::fs::write(&rw, b"").unwrap();
    assert!(android::kvm_ok(&rw));
    let ro = dir.join("ro");
    std::fs::write(&ro, b"").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o444)).unwrap();
    assert!(!android::kvm_ok(&ro));
    assert!(!android::kvm_ok(&dir.join("gone")));
}

#[test]
fn screen_run_takes_adb_and_serial_together_or_not_at_all() {
    let s = crate::run::parse(&words(&["a1", "adb=/x/adb", "serial=emulator-5560"])).unwrap();
    assert_eq!(
        s.android,
        Some(Android {
            adb: "/x/adb".into(),
            serial: "emulator-5560".into()
        })
    );
    assert_eq!(crate::run::parse(&words(&["a1"])).unwrap().android, None);
    assert!(crate::run::parse(&words(&["a1", "adb=/x/adb"])).is_err());
    assert!(crate::run::parse(&words(&["a1", "serial=emulator-5560"])).is_err());
}

#[test]
fn facts_carry_android_only_when_registered() {
    let with = Facts {
        id: "a1".into(),
        android: Some(Android {
            adb: "/x/adb".into(),
            serial: SERIAL.into(),
        }),
        ..Facts::default()
    };
    let s = serde_json::to_string(&with).unwrap();
    assert_eq!(serde_json::from_str::<Facts>(&s).unwrap(), with);
    let without = serde_json::to_value(Facts::default()).unwrap();
    assert!(without.get("android").is_none(), "{without}");
}
