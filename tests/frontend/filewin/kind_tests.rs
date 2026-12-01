//! 种类怎么画：每一种一个图标（隐藏由后端判，不在这里）。

use super::*;

/// 全部种类（逐个对图标）。
const ALL: [FileClass; 8] = [
    FileClass::Folder,
    FileClass::Text,
    FileClass::Code,
    FileClass::Image,
    FileClass::Archive,
    FileClass::Pdf,
    FileClass::Link,
    FileClass::Other,
];

#[test]
fn every_class_has_its_own_icon() {
    let icons: std::collections::BTreeSet<&str> = ALL.iter().map(|k| icon(*k)).collect();
    assert_eq!(icons.len(), ALL.len());
}
