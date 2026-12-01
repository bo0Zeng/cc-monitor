//! `sop.md`：照一份录制写成能泛化的说明（SKILL.md 那样的头 · 一句 · 参数表 · 一步一行，用控件的名字说、不写坐标）。
//! 字全取文案表 `beScreens.sop.*`。

use super::step::{Action, Dir, Hands, Target};
use copy_core::copy_text;

fn dir_word(d: Dir) -> String {
    match d {
        Dir::Left => copy_text("beScreens.sop.dirLeft", &[]),
        Dir::Right => copy_text("beScreens.sop.dirRight", &[]),
        Dir::Above => copy_text("beScreens.sop.dirAbove", &[]),
        Dir::Below => copy_text("beScreens.sop.dirBelow", &[]),
    }
}

/// 一个目标怎么说：有名字的控件 ⇒ 「名字」；没名字有锚点 ⇒ 「锚点」旁边；都没有 ⇒ 按画面位置（附模板图）。
pub fn label(t: &Target) -> String {
    if let Some(s) = t.selector.as_ref().filter(|s| !s.name.trim().is_empty()) {
        return copy_text(
            "beScreens.sop.named",
            &[("name", &s.name), ("role", &s.role)],
        );
    }
    if let Some(a) = &t.anchor {
        return copy_text(
            "beScreens.sop.nearAnchor",
            &[("text", &a.text), ("dir", &dir_word(a.dir))],
        );
    }
    let pos = copy_text("beScreens.sop.byPosition", &[]);
    match &t.template {
        Some(f) => format!("{pos} ![]({f})"),
        None => pos,
    }
}

/// 一步一句。
fn sentence(a: &Action, t: &Target) -> String {
    let name = label(t);
    match a {
        Action::Click { .. } => copy_text("beScreens.sop.click", &[("target", &name)]),
        Action::Double { .. } => copy_text("beScreens.sop.double", &[("target", &name)]),
        Action::Drag { to } => copy_text(
            "beScreens.sop.drag",
            &[("target", &name), ("to", &label(to))],
        ),
        Action::Scroll { down: true, steps } => copy_text(
            "beScreens.sop.scrollDown",
            &[("target", &name), ("steps", &steps.to_string())],
        ),
        Action::Scroll { down: false, steps } => copy_text(
            "beScreens.sop.scrollUp",
            &[("target", &name), ("steps", &steps.to_string())],
        ),
        Action::Keys { keys } => copy_text("beScreens.sop.keys", &[("keys", keys)]),
        Action::Type { text } => {
            copy_text("beScreens.sop.type", &[("target", &name), ("text", text)])
        }
        Action::Select { item } => copy_text("beScreens.sop.select", &[("item", item)]),
    }
}

/// 那一句：在哪几个窗口做了几步，加一句猜测（最后一个窗口的标题 ＋ 最后一步做了什么）。
pub fn summary(h: &Hands) -> String {
    let mut titles: Vec<&str> = Vec::new();
    for s in &h.steps {
        let t = s.window.title.as_str();
        if !t.is_empty() && !titles.contains(&t) {
            titles.push(t);
        }
    }
    let sep = copy_text("kit.text.sep", &[]);
    let guess = match h.steps.last() {
        Some(s) => copy_text(
            "beScreens.sop.guess",
            &[
                ("title", &s.window.title),
                ("last", &sentence(&s.action, &s.target)),
            ],
        ),
        None => String::new(),
    };
    copy_text(
        "beScreens.sop.summary",
        &[
            ("windows", &titles.join(&sep)),
            ("steps", &h.steps.len().to_string()),
            ("guess", &guess),
        ],
    )
}

/// 整份 `sop.md`。
pub fn render(h: &Hands) -> String {
    let one = summary(h).replace('\n', " ");
    let mut out = format!(
        "---\nname: screen-{}-{}\ndescription: {}\n---\n\n{}\n",
        h.screen, h.n, one, one
    );
    if !h.params.is_empty() {
        out.push_str(&format!(
            "\n## {}\n\n| {} | {} | {} |\n|---|---|---|\n",
            copy_text("beScreens.sop.params", &[]),
            copy_text("beScreens.sop.paramName", &[]),
            copy_text("beScreens.sop.paramValue", &[]),
            copy_text("beScreens.sop.paramStep", &[]),
        ));
        for p in &h.params {
            out.push_str(&format!(
                "| `{{{}}}` | {} | {} |\n",
                p.name, p.value, p.step
            ));
        }
    }
    out.push_str(&format!(
        "\n## {}\n\n",
        copy_text("beScreens.sop.steps", &[])
    ));
    let mut window = String::new();
    for s in &h.steps {
        if s.window.title != window && !s.window.title.is_empty() {
            window = s.window.title.clone();
            out.push_str(&format!(
                "{}\n",
                copy_text("beScreens.sop.inWindow", &[("title", &window)])
            ));
        }
        let mut line = format!("{}. {}", s.n, sentence(&s.action, &s.target));
        if s.wait.appears {
            line.push_str(&copy_text("kit.text.sep", &[]));
            line.push_str(&copy_text("beScreens.sop.waitAppears", &[]));
        }
        out.push_str(&line);
        out.push('\n');
    }
    out
}
