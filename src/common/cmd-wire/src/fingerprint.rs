//! 形状指纹：类型的 TS 声明及其递归引用的每个具名类型逐行拼接后的 FNV-1a 32 位值，8 位十六进制。
//! 只在测试构建（或开启 `ts` feature）中编译；两张表由测试从类型计算生成。
//! 帧表 [`crate::frame_shapes`] 由 `of_ty` 计算，声明先经 [`shape_text`] 去掉注释（只认形状）；
//! 命令表 [`crate::shapes`] 由后端测试 `tests/backend/wire/typed_support.rs` 的 `Shape::fingerprint` 计算，目前仍拼接带注释的原始声明。

use std::collections::BTreeMap;

/// 类型的 TS 名称，以及它与其递归引用的每个具名类型的声明（按名称排序、去重）。
pub struct Ty {
    pub name: String,
    pub decls: BTreeMap<String, String>,
    /// 每个具名类型（键同 `decls`）位于生成目录的哪个子目录：功能名，根目录为空串。不计入指纹，用于界面命令表生成 import。
    pub homes: BTreeMap<String, String>,
}

struct Collect<'a> {
    cfg: &'a ts_rs::Config,
    decls: BTreeMap<String, String>,
    homes: BTreeMap<String, String>,
}

impl ts_rs::TypeVisitor for Collect<'_> {
    fn visit<T: ts_rs::TS + 'static + ?Sized>(&mut self) {
        let Some(path) = T::output_path() else {
            return; // 内联类型（基本类型 · 容器）：其形状包含在引用它的声明中
        };
        let name = T::name(self.cfg);
        if self.decls.contains_key(&name) {
            return;
        }
        // 输出路径 `…/generated/<T>.ts` ⇒ 根目录；`…/generated/<功能>/<T>.ts` ⇒ 该功能。
        let dir = path
            .parent()
            .and_then(|d| d.file_name())
            .map(|d| d.to_string_lossy().to_string())
            .unwrap_or_default();
        self.homes.insert(
            name.clone(),
            if dir == "generated" {
                String::new()
            } else {
                dir
            },
        );
        self.decls.insert(name, T::decl(self.cfg));
        T::visit_dependencies(self);
    }
}

/// `T` 的 [`Ty`]。
pub fn ty_of<T: ts_rs::TS + 'static>() -> Ty {
    let cfg = ts_rs::Config::default();
    let mut c = Collect {
        cfg: &cfg,
        decls: Default::default(),
        homes: Default::default(),
    };
    ts_rs::TypeVisitor::visit::<T>(&mut c);
    // `()` 之类的内联类型 ⇒ 上一步未记录；仍遍历其依赖。
    T::visit_dependencies(&mut c);
    Ty {
        name: T::name(&cfg),
        decls: c.decls,
        homes: c.homes,
    }
}

/// 文本的 FNV-1a 32 位值，8 位十六进制。
pub fn fnv32(text: &str) -> String {
    format!("{:08x}", crate::fnv::fnv1a32(text.as_bytes()))
}

/// 类型的形状指纹：类型名 ＋ 每份声明去掉注释后的形状文本（[`shape_text`]）逐行拼接（只有本包的测试使用）。
/// 只认形状：文档注释（字段说明）改写不改变指纹。
#[cfg(test)]
pub(crate) fn of_ty(ty: &Ty) -> String {
    let mut text = format!("{}\n", ty.name);
    for (name, decl) in &ty.decls {
        text.push_str(&format!("{name}\n{}\n", shape_text(decl)));
    }
    fnv32(&text)
}

/// 一份 TS 声明的形状文本：去掉 `/* … */`（含 JSDoc）与 `// …` 注释，连续空白合并为一个空格、去掉首尾空白。
/// 字符串字面量（`"…"` · `'…'` · `` `…` ``）里的内容原样保留。
pub fn shape_text(decl: &str) -> String {
    let mut out = String::with_capacity(decl.len());
    let mut chars = decl.chars().peekable();
    let mut space = false;
    while let Some(c) = chars.next() {
        match c {
            '"' | '\'' | '`' => {
                if space && !out.is_empty() {
                    out.push(' ');
                }
                space = false;
                out.push(c);
                while let Some(d) = chars.next() {
                    out.push(d);
                    if d == '\\' {
                        if let Some(e) = chars.next() {
                            out.push(e);
                        }
                    } else if d == c {
                        break;
                    }
                }
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut prev = '\0';
                for d in chars.by_ref() {
                    if prev == '*' && d == '/' {
                        break;
                    }
                    prev = d;
                }
                space = true;
            }
            '/' if chars.peek() == Some(&'/') => {
                for d in chars.by_ref() {
                    if d == '\n' {
                        break;
                    }
                }
                space = true;
            }
            c if c.is_whitespace() => space = true,
            c => {
                if space && !out.is_empty() {
                    out.push(' ');
                }
                space = false;
                out.push(c);
            }
        }
    }
    out
}

#[cfg(test)]
#[path = "../../../../tests/common/cmd-wire/fingerprint_tests.rs"]
mod tests;
