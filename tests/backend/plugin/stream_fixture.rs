//! 假插件：测试时写出来的一份 sh 小程序（插件流 `link` 与两种绑定 `bind` 的判据共用）。把收到的标准输入原样接在旁边那份
//! `stdin` 后面（起几次接几份），印给定的那几行，退给定的码；`nap` 的那一份先睡够久（只给期限那一格用）。起一次答一次，不重试。

use std::path::{Path, PathBuf};

/// 一份写全各格的插件清单那一行：命令 `<name>-read` 一条，不写 `start`。
pub(crate) fn manifest_line(name: &str, interface: u32) -> String {
    manifest_with(name, interface, &[&format!("{name}-read")], false)
}

/// 同 [`manifest_line`]，命令名 · 写不写 `start` 是参数（撞命令名 · 起来时跑的那几格用）。命令名带 `-in` 结尾的收入参。
pub(crate) fn manifest_with(name: &str, interface: u32, commands: &[&str], start: bool) -> String {
    let commands = commands
        .iter()
        .map(|c| {
            let input = if c.ends_with("-in") {
                r#"{"type":"object"}"#
            } else {
                "null"
            };
            format!(r#"{{"name":"{c}","summary":"{c} 一句","input":{input},"mutates":false}}"#)
        })
        .collect::<Vec<_>>()
        .join(",");
    format!(
        r#"{{"kind":"manifest","name":"{name}","summary":"s","interface":{interface},"tier":"optional","needs":[],"life":"on_demand","commands":[{commands}],"topics":["{name}"],"products":[],"machine_kinds":[],"remote":null,"watch":[],"start":{start},"version":"0.1.0"}}"#
    )
}

/// 一份假插件：根目录（`stdin` 落在这里）与程序本身。
pub(crate) struct Fake {
    pub(crate) root: PathBuf,
    pub(crate) bin: PathBuf,
}

impl Fake {
    /// 它收到的标准输入（没起过 ⇒ 空串）。
    pub(crate) fn fed(&self) -> String {
        std::fs::read_to_string(self.root.join("stdin")).unwrap_or_default()
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// 在 `tag` 那一处写一份：印 `lines`、退 `code`；`nap` ⇒ 印之前先睡 30 秒。
pub(crate) fn fake(tag: &str, lines: &[String], code: i32, nap: bool) -> Fake {
    let root = std::env::temp_dir().join(format!("psf-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("建夹具根");
    let bin = root.join("plug");
    let mut s = format!("#!/bin/sh\ncat >> '{}'\n", root.join("stdin").display());
    if nap {
        s.push_str("sleep 30\n");
    }
    s.push_str("cat <<'END'\n");
    for l in lines {
        s.push_str(l);
        s.push('\n');
    }
    s.push_str(&format!("END\nexit {code}\n"));
    put(&bin, &s);
    Fake { root, bin }
}

/// 带执行位写（unix 上经 `test_home::write_exe`，旁边别的判据线程正 fork 时起它也不撞 `ETXTBSY`）。
fn put(f: &Path, text: &str) {
    #[cfg(unix)]
    test_home::write_exe(f, text);
    #[cfg(not(unix))]
    std::fs::write(f, text).expect("写假插件");
}
