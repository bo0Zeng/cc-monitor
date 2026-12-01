use super::*;

// 三个同名（TS 名都是 `Probe`）的探针类型：`a` 与 `b` 只差文档注释，`c` 差一个字段的类型。
// 三份只当 ts-rs 的类型形状来比指纹，不建值、不读字段 ⇒ 死代码检查放过这三个模块。
#[allow(dead_code)]
mod a {
    /// 探针：原来的说明。
    #[derive(ts_rs::TS)]
    #[ts(rename = "Probe")]
    pub struct Probe {
        /// 字段说明，原来的写法。
        pub x: u32,
        pub y: String,
    }
}

#[allow(dead_code)]
mod b {
    /// 探针：改过的说明，多写了一句。
    #[derive(ts_rs::TS)]
    #[ts(rename = "Probe")]
    pub struct Probe {
        /// 字段说明，改过的写法；另带 `反引号` 与 // 双斜线。
        pub x: u32,
        /// 原来没有说明的字段，现在有了。
        pub y: String,
    }
}

#[allow(dead_code)]
mod c {
    /// 探针：原来的说明。
    #[derive(ts_rs::TS)]
    #[ts(rename = "Probe")]
    pub struct Probe {
        /// 字段说明，原来的写法。
        pub x: String,
        pub y: String,
    }
}

/// 只改文档注释 ⇒ 形状指纹不变；改字段类型 ⇒ 指纹变。
#[test]
fn a_doc_comment_does_not_move_the_fingerprint() {
    let ta = ty_of::<a::Probe>();
    let tb = ty_of::<b::Probe>();
    let tc = ty_of::<c::Probe>();
    assert_ne!(
        ta.decls, tb.decls,
        "前提：两份声明的文字本该不同（注释在声明里）—— 不然本条在空转"
    );
    assert_eq!(of_ty(&ta), of_ty(&tb), "只差注释，指纹却变了");
    assert_ne!(of_ty(&ta), of_ty(&tc), "正控：字段类型变了，指纹该变");
}

/// 剥注释不碰字符串字面量里的 `//` 与 `/*`。
#[test]
fn comment_markers_inside_string_literals_stay() {
    assert_eq!(
        shape_text("type T = \"a//b\" | \"c/*d*/\";"),
        "type T = \"a//b\" | \"c/*d*/\";"
    );
    assert_eq!(
        shape_text("type T = {\n  /** 说明 */\n  x: number, // 尾注\n};"),
        "type T = { x: number, };"
    );
}
