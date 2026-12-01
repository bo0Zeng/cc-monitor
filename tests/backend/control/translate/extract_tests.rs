//! 抽字与回填 · 不送：代码块 · 行内代码 · 路径不进送去翻的字，回填后代码块与原文逐字节相同；占位少 · 多 · 重都交「译文对不上原文」；
//! 原文里的 ⟦ ⟧ 照占位送出、原样换回；`skip` 照目标语言与字母类判。夹具只造结构，正文是占位字。

use super::{extract, fill};
use crate::control::translate::skip::skip;
use crate::control::translate::unit::{Unit, UnitBody};
use cmd_wire::sessions::record::md::{Inl, InlNode, MdBlock};
use cmd_wire::translate::{Alt, Lang, TranslateAt};

fn s(t: &str) -> Inl {
    Inl::S(t.to_string())
}

fn unit(blocks: Vec<MdBlock>) -> Unit {
    Unit {
        id: "r".into(),
        at: TranslateAt::Prose { b: 0, s: 0 },
        body: UnitBody::Prose(blocks),
    }
}

fn code() -> MdBlock {
    MdBlock::Code {
        lang: Some("rust".into()),
        x: "if token.expired() {\n    return Err(E);\n}".into(),
        cont: false,
    }
}

fn mixed() -> Unit {
    unit(vec![
        MdBlock::P {
            k: vec![
                s("The problem is "),
                Inl::N(InlNode::C {
                    x: "refresh_token".into(),
                }),
                s(" in src/auth/session.rs, "),
                Inl::N(InlNode::B {
                    k: vec![s("really")],
                }),
                s(" bad."),
            ],
        },
        code(),
        MdBlock::H {
            level: 2,
            k: vec![s("Next")],
        },
    ])
}

#[test]
fn code_inline_code_and_paths_stay_out_of_the_words() {
    let x = extract(&mixed());
    assert_eq!(
        x.items.len(),
        2,
        "段落 · 标题各一条，代码块不抽：{:?}",
        x.items
    );
    assert!(!x.items[0].contains("refresh_token"));
    assert!(!x.items[0].contains("src/auth/session.rs"));
    assert!(!x.items.iter().any(|i| i.contains("expired")));
}

#[test]
fn filled_back_the_code_block_is_byte_identical() {
    let x = extract(&mixed());
    // 照抽出来的占位写一份「译文」：字换掉，占位原样留。
    let texts: Vec<String> = x
        .items
        .iter()
        .map(|i| {
            i.replace("The problem is", "问题在")
                .replace("bad.", "糟。")
                .replace("Next", "下一步")
        })
        .collect();
    let Alt::Prose { blocks } = fill(&x, &texts).unwrap();
    assert_eq!(blocks[1], code(), "代码块逐字节相同");
    let MdBlock::P { k } = &blocks[0] else {
        panic!()
    };
    assert!(k.contains(&Inl::N(InlNode::C {
        x: "refresh_token".into()
    })));
    assert!(k
        .iter()
        .any(|i| matches!(i, Inl::S(t) if t == "src/auth/session.rs")));
    assert!(k
        .iter()
        .any(|i| matches!(i, Inl::N(InlNode::B { k }) if k == &vec![s("really")])));
    assert_eq!(
        blocks[2],
        MdBlock::H {
            level: 2,
            k: vec![s("下一步")]
        }
    );
}

#[test]
fn a_missing_extra_or_repeated_placeholder_is_a_mismatch() {
    let x = extract(&mixed());
    let first = x.items[0].clone();
    let n0 = first.find('⟦').unwrap();
    let n1 = first[n0..].find('⟧').unwrap() + n0 + '⟧'.len_utf8();
    let hole = first[n0..n1].to_string();
    let cases = [
        first.replacen(&hole, "", 1), // 少一个
        format!("{first} ⟦99⟧"),      // 多一个（不是这一条的）
        format!("{first} {hole}"),    // 重一个
    ];
    for bad in cases {
        let texts = vec![bad.clone(), x.items[1].clone()];
        let err = fill(&x, &texts).expect_err(&bad);
        assert_eq!(err.code.as_deref(), Some("mismatch"), "{bad}");
    }
    assert!(fill(&x, &[x.items[0].clone()]).is_err(), "条数不对");
}

fn para(text: &str) -> Unit {
    unit(vec![MdBlock::P { k: vec![s(text)] }])
}

#[test]
fn skip_follows_the_target_language() {
    let x = |t: &str| extract(&para(t));
    // 目标 zh
    assert!(skip(&x("已经改好了，测试全过。"), Lang::Zh));
    assert!(!skip(&x("All tests pass."), Lang::Zh));
    assert!(skip(&extract(&unit(vec![code()])), Lang::Zh), "全是代码");
    assert!(skip(&x("123 / 456 !"), Lang::Zh), "只剩数字 · 标点");
    // 30% 两边：3 个汉字 ＋ 7 个拉丁 ＝ 30%；2 ＋ 7 ≈ 22%。
    assert!(skip(&x("中文字 abcdefg"), Lang::Zh));
    assert!(!skip(&x("中文 abcdefgh"), Lang::Zh));
    // 目标 en
    assert!(!skip(&x("Fine 好"), Lang::En));
    assert!(skip(&x("All fine."), Lang::En));
}

/// 一行内树拼回的字（只认字与成对外壳里的字）。
fn flat(k: &[Inl]) -> String {
    k.iter()
        .map(|i| match i {
            Inl::S(t) => t.clone(),
            Inl::N(
                InlNode::B { k } | InlNode::I { k } | InlNode::Del { k } | InlNode::A { k, .. },
            ) => flat(k),
            Inl::N(_) => String::new(),
        })
        .collect()
}

/// 去掉字里每个合规的占位（`⟦n⟧` · `⟦/n⟧`），剩下的。
fn without_holes(t: &str) -> String {
    let mut out = String::new();
    let mut rest = t;
    while let Some(at) = rest.find('⟦') {
        out.push_str(&rest[..at]);
        let after = &rest[at + '⟦'.len_utf8()..];
        let body = after.strip_prefix('/').unwrap_or(after);
        let digits = body.chars().take_while(char::is_ascii_digit).count();
        match body[digits..].strip_prefix('⟧') {
            Some(tail) if digits > 0 => rest = tail,
            _ => {
                out.push('⟦');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[test]
fn brackets_in_the_text_go_out_as_holes_and_come_back_as_themselves() {
    let text = "see ⟦0⟧ and x⟧y or ⟦1 here";
    let x = extract(&unit(vec![MdBlock::P {
        k: vec![
            s(text),
            Inl::N(InlNode::B {
                k: vec![s("x⟦y")]
            }),
        ],
    }]));
    // 送出去的字去掉合规的占位之后，一个括号都不剩。
    let item = &x.items[0];
    let bare = without_holes(item);
    assert!(
        !bare.contains('⟦') && !bare.contains('⟧'),
        "裸括号漏出去了：{item}"
    );
    // 模型照抄（占位不动）⇒ 回填成功、字与原文相同。
    let Alt::Prose { blocks } = fill(&x, &x.items).expect("照抄回来要填得回");
    let MdBlock::P { k } = &blocks[0] else {
        panic!()
    };
    assert_eq!(flat(k), format!("{text}x⟦y"));
}
