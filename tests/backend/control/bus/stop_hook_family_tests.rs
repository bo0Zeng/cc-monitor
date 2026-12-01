//! cc-bus 的 Stop 钩子照钩子入参认家：stdin 那一份带 `turn_id`（Codex 的 Stop 入参）⇒ 装 codex 那本词典写回包，
//! 不带 ⇒ claude 那本；不读 `CCBUS_ADAPT_AGENT`。
//! 拷一份脚本目录进沙箱，把两本词典的回包各换成认得出是哪本写的那一形；后端换成一个替身 ccm（认 `session-self` · `bus-peek` · `bus-commit`）。

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn scripts() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shared/bus/scripts")
}

/// 替身 ccm：照 `--<命令>` 答一份成品（有一封信 · 令牌 `t1`）。
const FAKE_CCM: &str = r#"#!/usr/bin/env bash
cat >/dev/null
case "$2" in
  --session-self) printf '{"sid":"s-1"}' ;;
  --bus-peek) printf '{"token":"t1","text":"hello"}' ;;
  --bus-commit) printf '{}' ;;
  *) exit 9 ;;
esac
"#;

/// 沙箱：脚本目录一份拷贝（两本词典各写自家名字；钩子直接起同目录的脚本 ⇒ 每份都经 `write_exe` 落成可执行的）· 替身 ccm。
fn sandbox(tag: &str) -> (PathBuf, PathBuf) {
    let root = test_home::scratch(&format!("ccbus-stop-{tag}"));
    let dir = root.join("scripts");
    std::fs::create_dir_all(&dir).unwrap();
    for name in test_home::list(&scripts()) {
        let mut s = std::fs::read_to_string(scripts().join(&name)).unwrap();
        for fam in ["claude", "codex"] {
            if name == format!("cc-bus-agent-{fam}.sh") {
                s.push_str(&format!(
                    "\nagent_block_reason() {{ printf '{{\"by\":\"{fam}\"}}'; }}\n"
                ));
            }
        }
        test_home::write_exe(&dir.join(&name), &s);
    }
    let ccm = root.join("ccm");
    test_home::write_exe(&ccm, FAKE_CCM);
    (root, dir)
}

/// 跑 Stop 钩子，stdin 喂 `input`；`adapt` ⇒ 另设 `CCBUS_ADAPT_AGENT`（钩子不该看它）。交回 stdout。
fn stop_hook(tag: &str, input: &str, adapt: Option<&str>) -> String {
    let (root, dir) = sandbox(tag);
    let mut c = Command::new("bash");
    c.arg(dir.join("cc-bus-stop-hook.sh"))
        .env("CCM_BIN", root.join("ccm"))
        .env("HOME", &root)
        .env_remove("CCBUS_ADAPT_AGENT")
        .env_remove("CCBUS_PEEK_MAX_LINES")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(a) = adapt {
        c.env("CCBUS_ADAPT_AGENT", a);
    }
    let mut child = c.spawn().unwrap();
    {
        use std::io::Write as _;
        let mut i = child.stdin.take().unwrap();
        i.write_all(input.as_bytes()).unwrap();
    }
    let out = child.wait_with_output().unwrap();
    let _ = std::fs::remove_dir_all(&root);
    String::from_utf8_lossy(&out.stdout).into_owned()
}

const CODEX_STOP: &str = r#"{"session_id":"s-1","turn_id":"turn-1","transcript_path":"/x/rollout.jsonl","cwd":"/x","hook_event_name":"Stop","model":"gpt-5","permission_mode":"default","stop_hook_active":false,"last_assistant_message":"ok"}"#;
const CLAUDE_STOP: &str = r#"{"session_id":"s-1","transcript_path":"/x/s-1.jsonl","cwd":"/x","permission_mode":"default","hook_event_name":"Stop","stop_hook_active":false}"#;

/// ★ Codex 形的钩子入参 ⇒ 用 codex 那本词典写回包。
#[test]
fn a_codex_stop_input_is_answered_with_the_codex_dictionary() {
    assert_eq!(stop_hook("codex", CODEX_STOP, None), r#"{"by":"codex"}"#);
}

/// ★ Claude 形的钩子入参 ⇒ claude 那本；环境里写着 codex 也不看。
#[test]
fn a_claude_stop_input_is_answered_with_the_claude_dictionary_whatever_the_env_says() {
    assert_eq!(
        stop_hook("claude", CLAUDE_STOP, Some("codex")),
        r#"{"by":"claude"}"#
    );
}

/// ★ 入参读不懂 ⇒ claude 那本，照常拦下喂回（不卡这一轮）。
#[test]
fn an_unreadable_stop_input_falls_back_to_the_claude_dictionary() {
    assert_eq!(stop_hook("junk", "not json", None), r#"{"by":"claude"}"#);
}
