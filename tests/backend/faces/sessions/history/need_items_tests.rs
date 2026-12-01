//! 扩展点 `need_items` 在 sessions 这一侧的那一口：没装 ⇒ 空；装了 ⇒ 照装的那一个交（递的是请求带来的时区）；
//! 装过一次再装 ⇒ 拒、第一次那一个留着。判的是一个本地的槽（同全进程那一个一形），不动全进程那一个。

use super::Slot;
use crate::common::time::Tz;
use crate::wire::needs::NeedAt;

fn at(workspace: &str) -> NeedAt {
    NeedAt {
        workspace: workspace.to_string(),
        slice: "片".to_string(),
        cell: None,
    }
}

#[test]
fn an_empty_slot_answers_nothing() {
    let slot = Slot::new();
    assert!((slot.installed())(&Tz::default()).is_empty());
}

#[test]
fn an_installed_slot_answers_what_was_installed() {
    let slot = Slot::new();
    assert!(slot
        .install(Box::new(|tz: &Tz| vec![at(&format!("{tz:?}"))]))
        .is_ok());
    assert_eq!(
        (slot.installed())(&Tz::default()),
        vec![at(&format!("{:?}", Tz::default()))]
    );
}

#[test]
fn a_second_install_is_refused_and_the_first_stays() {
    let slot = Slot::new();
    assert!(slot.install(Box::new(|_: &Tz| vec![at("一")])).is_ok());
    assert!(slot.install(Box::new(|_: &Tz| vec![at("二")])).is_err());
    assert_eq!((slot.installed())(&Tz::default()), vec![at("一")]);
}
