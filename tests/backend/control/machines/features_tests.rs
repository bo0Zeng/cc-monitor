//! 这台关了哪几个插件（`features.json`）：读的三态 · `features-set` 拒内核 · 拒被用着 · 拒认不得（一个字节不写）· 关得掉就写。家目录在临时目录里。
use super::*;
use crate::wire::spec::Tier;

const fn mk(name: &'static str, tier: Tier, needs: &'static [&'static str]) -> Feature {
    Feature {
        name,
        summary: "",
        commands: &[],
        topics: &[],
        products: &[],
        oneshots: &[],
        skills: &[],
        audience: &[],
        cardless: &[],
        hosted: None,
        flows: &[],
        tier,
        needs,
        start: &[],
        touches: &[],
        record_cells: None,
        need_items: None,
        relay_tap: None,
        title: None,
    }
}

/// 内核 `core` ＋ 可选 `toy` · `leaf` · `top`：`leaf` needs `toy`、`top` needs `leaf`。
const ALL: &[Feature] = &[
    mk("core", Tier::Core, &[]),
    mk("toy", Tier::Optional, &["core"]),
    mk("leaf", Tier::Optional, &["toy"]),
    mk("top", Tier::Optional, &["leaf"]),
];

fn set(home: &Path, off: &[&str]) -> Result<FeaturesSetReply, FeaturesSetErr> {
    let own = crate::platform::fs::Own::issue_at(home);
    answer_set_in(
        ALL,
        &own,
        &FeaturesSet {
            off: off.iter().map(|s| s.to_string()).collect(),
        },
    )
}

fn refused_said(r: Result<FeaturesSetReply, FeaturesSetErr>) -> String {
    match r {
        Err(FeaturesSetErr::Refused(s)) => s.said,
        other => panic!("该拒却是 {other:?}"),
    }
}

#[test]
fn the_file_reads_absent_present_and_unreadable() {
    use crate::common::own_state::Read;
    let home = test_home::scratch("features-read");
    assert!(
        matches!(read_off(&home), Read::Absent),
        "没有这份 ⇒ 没有那一态"
    );
    set(&home, &["top", "leaf", "toy"]).unwrap();
    match read_off(&home) {
        Read::Present(o) => assert_eq!(o.off, ["top", "leaf", "toy"]),
        _ => panic!("写了读不回"),
    }
    std::fs::write(path_in(&home), "{not json").unwrap();
    assert!(
        matches!(read_off(&home), Read::Unreadable(_)),
        "读不懂 ⇒ 读不懂那一态"
    );
}

#[test]
fn set_refuses_core_needed_and_unknown_without_writing_a_byte() {
    let home = test_home::scratch("features-refuse");
    assert_eq!(
        refused_said(set(&home, &["core"])),
        copy_text("beFeatures.refuse.core", &[("name", "core")])
    );
    assert_eq!(
        refused_said(set(&home, &["toy"])),
        copy_text(
            "beFeatures.refuse.needed",
            &[("name", "toy"), ("users", "leaf")]
        )
    );
    assert_eq!(
        refused_said(set(&home, &["nope"])),
        copy_text("beFeatures.refuse.unknown", &[("name", "nope")])
    );
    assert!(!path_in(&home).exists(), "拒了还写了盘");
}

#[test]
fn set_writes_what_can_be_turned_off_and_says_restart() {
    let home = test_home::scratch("features-write");
    let r = set(&home, &["top"]).unwrap();
    assert_eq!(r.said, copy_text("beFeatures.set.restart", &[]));
    match read_off(&home) {
        crate::common::own_state::Read::Present(o) => assert_eq!(o.off, ["top"]),
        _ => panic!("没写成"),
    }
}

#[test]
fn unhooked_is_refused_with_its_sentence() {
    let s = unhooked();
    assert_eq!(s.code.as_deref(), Some("refused"));
    assert_eq!(s.said, copy_text("beFeatures.hook.missing", &[]));
}

/// ★ 每个失败出口都带写好的那一句（不空）：关不掉三种 · 写不成（家那一层被一份文件占着）· 没接上。
#[test]
fn every_failure_exit_says_something() {
    use crate::wire::typed::Codes as _;
    let said = |e: FeaturesSetErr| {
        let s = e.into_said();
        assert!(!s.said.trim().is_empty(), "{:?} 那一句是空的", s.code);
    };
    let home = test_home::scratch("features-fail");
    for off in [&["core"][..], &["toy"], &["nope"]] {
        said(set(&home, off).expect_err("该拒"));
    }
    let blocked = home.join("blocked");
    std::fs::write(&blocked, b"x").unwrap();
    let e = set(&blocked, &["top"]).expect_err("家那一层是文件，写不成");
    assert!(matches!(e, FeaturesSetErr::IoFailed(_)), "{e:?}");
    said(e);
    assert!(!unhooked().said.trim().is_empty());
}
