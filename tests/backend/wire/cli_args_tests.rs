const READ_ARGS_CODES: &[&str] = &[
    "bad_args",
    "bad_request",
    "args_too_large",
    "no_input",
    "stdin_read_failed",
];

/// ★ [`READ_ARGS_CODES`]（`read_args` 会回的码）就是读入参那一处真会回的码（两向）：本文件（`wire/cli_args.rs`）生产源码里交给错误出口的蛇形字面量。
#[test]
fn the_read_args_codes_are_the_ones_that_section_returns() {
    let src = guard_core::strip_comment_lines(&guard_core::production_code(include_str!(
        "../../../src/backend/wire/cli_args.rs"
    )));
    for f in [
        "fn source_of(",
        "fn decode_argv(",
        "fn read_stdin_within<",
        "fn read_args<",
        "fn read_input<",
    ] {
        assert!(
            src.contains(f),
            "读入参那一处没有 `{f}` —— 读的不是那个文件"
        );
    }
    let seg = src.as_str();
    let mut found: Vec<String> = Vec::new();
    for (i, _) in seg.match_indices('(') {
        let after = seg[i + 1..].trim_start();
        let Some(rest) = after.strip_prefix('"') else {
            continue;
        };
        let Some(end) = rest.find('"') else { continue };
        let lit = &rest[..end];
        // 交码的两形：`Said::new("码", ..)` · `.coded("码")`。
        let coded = seg[..i].ends_with("coded");
        if (coded || rest[end + 1..].trim_start().starts_with(','))
            && lit.contains('_')
            && lit.chars().all(|c| c.is_ascii_lowercase() || c == '_')
        {
            found.push(lit.to_string());
        }
    }
    found.sort();
    found.dedup();
    let mut want: Vec<String> = READ_ARGS_CODES.iter().map(|c| c.to_string()).collect();
    want.sort();
    assert_eq!(
        found, want,
        "读入参那一处回的码 ≠ `READ_ARGS_CODES`（两向）"
    );
}

/// `bad_args` 造的是一份带码的契约错 `Said`：码 `bad_args`，那一句只有「请求格式不对」，哪里不对（诊断）进原话。
#[test]
fn bad_args_is_a_coded_said() {
    let s = super::bad_args("x");
    assert_eq!(s.code.as_deref(), Some("bad_args"));
    assert_eq!(
        s.said,
        copy_core::copy_text("beContract.malformed.say", &[])
    );
    assert_eq!(s.raw.as_deref(), Some("x"));
}

/// 读入参那几处的契约错（argv 解不开 · 超上限）都交整份：那一句只有「请求格式不对」，诊断进原话、码照各自的。
#[test]
fn every_read_args_refusal_keeps_its_diagnostic_as_raw() {
    let say = copy_core::copy_text("beContract.malformed.say", &[]);
    let flag = crate::wire::cli_words::ARGS_B64_FLAG.to_string();
    let quiet = std::time::Duration::from_millis(10);
    let not_b64 =
        super::read_args(&[flag.clone(), "@@@@".into()], std::io::empty(), quiet).unwrap_err();
    assert_eq!(not_b64.code.as_deref(), Some("bad_request"));
    assert_eq!(not_b64.said, say);
    assert!(
        not_b64
            .raw
            .as_deref()
            .unwrap_or_default()
            .contains("base64"),
        "{not_b64:?}"
    );
    let huge = "A".repeat(super::MAX_ARGS_B64_LEN.as_len() + 4);
    let over = super::read_args(&[flag, huge], std::io::empty(), quiet).unwrap_err();
    assert_eq!(over.code.as_deref(), Some("args_too_large"));
    assert_eq!(over.said, say);
    assert!(
        over.raw.as_deref().unwrap_or_default().contains("cap"),
        "{over:?}"
    );
}

/// 读 stdin 读坏了（下层报 I/O 错 · 读到的不是 UTF-8）⇒ `stdin_read_failed`：那一句是表里的「读取入参失败 · 原因词」，
/// 下层原话进原话、不上句子（句子里不出英文）。
#[test]
fn a_broken_stdin_says_the_table_sentence_and_keeps_the_os_words_as_raw() {
    struct Broken;
    impl std::io::Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "pipe went away",
            ))
        }
    }
    let said_of = |kind: std::io::ErrorKind| {
        copy_core::copy_text(
            "beCliArgs.stdin.readFailed",
            &[("why", &copy_core::io_reason(kind))],
        )
    };
    for one_line in [false, true] {
        let s = super::read_input(std::io::BufReader::new(Broken), one_line).unwrap_err();
        assert_eq!(
            s.code.as_deref(),
            Some("stdin_read_failed"),
            "one_line {one_line}"
        );
        assert_eq!(
            s.said,
            said_of(std::io::ErrorKind::PermissionDenied),
            "one_line {one_line}"
        );
        assert!(
            s.raw
                .as_deref()
                .is_some_and(|r| r.contains("pipe went away")),
            "下层原话没进原话：{s:?}"
        );
    }
    let s = super::read_input(&[0xffu8, 0xfe][..], false).unwrap_err();
    assert_eq!(s.code.as_deref(), Some("stdin_read_failed"));
    assert_eq!(s.said, said_of(std::io::ErrorKind::InvalidData));
    assert!(
        s.raw.as_deref().is_some_and(|r| r.contains("utf-8")),
        "{s:?}"
    );
}
