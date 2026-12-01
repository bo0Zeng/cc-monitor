use super::super::{equal, rule, File, Repo};

/// `(相对仓根的路径, 类别, 说明 + 谁退役它)`，按文件两向相等（产名的本体只许一个文件，由下面那条钉）。
///
/// 类别：`producer-target`（S12 要留的两族）· `producer-duplicate`（要退役的副本，
/// **必须写退役归属**）· `consumer`（只判名字形状、不产名）。
const REGISTERED: &[(&str, &str, &str)] = &[
    // 前端那两格出表：`src/remote-launch.ts`（`deriveTmuxName`，原 `producer-target`）整份删、
    //   `src/frontend/ui/fork-launch.ts`（`forkTmuxName` 的 `-fork-cc`，原 `producer-duplicate` 退役归 U11）随派生 ＋ 避让一起搬进后端。
    //   ⇒ 前端零产名点（起会话时那台自己铸）；后端那一份从「副本」翻成**唯一本体**。
    (
        // 产名的唯一本体在后端（`derive_tmux_name`）。
        "src/backend/control/sessions/launch/ccm/plan.rs",
        "producer-target",
        "本体：`derive_tmux_name`（cwd 派生 `<项目名>-cc`，空 ⇒ `session-cc`）＋ `fork_tmux_base`（分叉 `<源名>-fork-cc`）。\
全仓唯一一份：`ccm` 起会话与 `session-open` 铸名都走它，\
             撞名避让走同文件的 `next_free_name`（`mint_tmux_name`，只收会话快照那张 `TakenNames`）。\
             ★★ 没有 sid 派生那一族（`pickFreshTmuxName`，用户 `R55`「要是可读的名字 / 不要id」）；\
             sid 骑在 `@ccm_sid` 上。",
    ),
    (
        "src/backend/control/sessions/terminals/gate_rules.rs",
        "consumer",
        "`is_ccm_tmux_name` —— 只**判**名字形状（§34 Gate 2 的本地那半），**不产名**。\
             登记它是为了让上面那条「多一处就红」不会被消费点噪音淹掉。\
             ⚠ **F03 从 `src/frontend/shell/src/tmux.rs` 搬到这里**：判定收进共享 crate，\
             monitor 与后端共用同一份（定框 C1）。本条棘轮当场红了 —— \
             **它就该红**：被测对象搬家，判据要跟着走，而不是让它悄悄少扫一处。\
共享 crate 收回后端模块（monitor 那一侧的门删了）⇒ 住址跟着换。",
    ),
];

/// 一份文件里找那一形的文本：`.rs` 取 [`File::prod`]（连测试段一起剥）；`.ts` 照 TS 词法只抹注释、串留着（找的那一形以收尾引号结尾）。
fn production(f: &File) -> String {
    if f.rel.ends_with(".rs") {
        return f.prod().to_string();
    }
    guard_core::code_and_strings(f.text(), guard_core::Lang::Ts)
}

/// 「`-cc` / `_cc` 紧跟收尾引号」—— 见模块头注：裸查 `-cc` 会撞 CSS 类名。
fn hits(src: &str) -> usize {
    src.lines()
        .filter(|l| {
            ["-cc\"", "-cc'", "-cc`", "_cc\"", "_cc'", "_cc`"]
                .iter()
                .any(|p| l.contains(p))
        })
        .count()
}

/// 扫描面：`src/**/*.ts`（排除测试与声明文件）＋ 壳那棵的全部人群 ＋ `src/common` ＋ **整棵 `src/backend`** 的 `.rs`。
/// 产名的本体与判名的那一份都住后端：后端只扫那两份就是拿登记表当人群（找到的恒等于登记的）。
/// 人群为空当场红由 [`Repo::under`] / [`Repo::crate_tree`] 判。
fn scan_files(repo: &Repo) -> Vec<&File> {
    let mut files: Vec<&File> = repo
        .under(&["src"], &["ts"])
        .into_iter()
        .filter(|f| {
            let name = f.rel.rsplit('/').next().unwrap_or(&f.rel);
            !name.contains(".vitest.") && !name.contains(".test.") && !name.ends_with(".d.ts")
        })
        .collect();
    files.extend(repo.crate_tree("src/frontend/shell", &["rs"]));
    files.extend(repo.under(&["src/common", "src/backend"], &["rs"]));
    files.sort_by(|a, b| a.rel.cmp(&b.rel));
    files.dedup_by(|a, b| a.rel == b.rel);
    files
}

/// 产名的文件（仓根相对）。
fn scan(repo: &Repo) -> Vec<String> {
    scan_files(repo)
        .into_iter()
        .filter(|f| hits(&production(f)) > 0)
        .map(|f| f.rel.clone())
        .collect()
}

/// ★ 抽取器自检：量的是 `scan_files()` 本身（不是同样构造的副本）——前端入口、壳入口、后端里不在登记表上的两份都在人群里。
#[test]
fn the_scan_actually_reads_all_four_surfaces() {
    rule(|repo| {
        let files: Vec<&str> = scan_files(repo).iter().map(|f| f.rel.as_str()).collect();
        for want in [
            "src/frontend/ui/main.ts",
            "src/frontend/shell/src/lib.rs",
            "src/backend/lib.rs",
            "src/backend/control/sessions/launch/ccm/mod.rs",
        ] {
            assert!(
                files.contains(&want),
                "扫描面里没有 `{want}`（人群 {} 份）—— 遍历缩水，产名点会从缝里漏过去",
                files.len()
            );
        }
    });
}

/// 正控：认法认得出 `.rs` 与 `.ts` 里的那一形，认不出注释里的。
#[test]
fn the_needle_sees_a_minted_name() {
    let repo = Repo::synthetic(&[
        (
            "src/backend/x.rs",
            "fn n(s: &str) -> String {\n    format!(\"{s}-cc\")\n}\n",
        ),
        (
            "src/frontend/ui/y.ts",
            "/**\n * 名字 `a-cc`\n */\nconst n = `${p}-cc`;\n",
        ),
        (
            "src/frontend/ui/z.ts",
            "// const n = 'x-cc';\nconst m = 1;\n",
        ),
    ]);
    let got: Vec<usize> = [
        "src/backend/x.rs",
        "src/frontend/ui/y.ts",
        "src/frontend/ui/z.ts",
    ]
    .iter()
    .map(|r| hits(&production(repo.file(r))))
    .collect();
    assert_eq!(got, vec![1, 1, 0], "认法坏了");
}

/// ★ 目录内容 == 登记表（按文件两向）：多一处产名的文件 ⇒ 红；退役了 ⇒ 也红。
#[test]
fn the_session_name_producers_match_the_registry_count_for_count() {
    rule(|repo| {
        equal(
            "会话名产出点与登记表（多一处 = 又开了一个产出点，S12 要收敛到 2 个，别往回走；少一处 = 退役了一份，把登记表那条删掉）",
            scan(repo),
            REGISTERED.iter().map(|(f, ..)| f.to_string()),
        );
    });
}

/// ★ 每个 `producer-duplicate` 都必须写明**谁退役它** —— 那是它与 `producer-target` 的分界。
#[test]
fn every_duplicate_producer_names_its_retirement_owner() {
    let mut targets = 0usize;
    for (f, kind, why) in REGISTERED {
        assert!(
            matches!(*kind, "producer-target" | "producer-duplicate" | "consumer"),
            "{f} 的类别 {kind:?} 不在三类里"
        );
        match *kind {
            "producer-duplicate" => {
                assert!(why.contains("退役归"), "{f} 记成副本却没说谁退役它");
            }
            "producer-target" => targets += 1,
            _ => {}
        }
    }
    assert_eq!(
        targets, 1,
        "产名的本体只许一个文件 —— 今天是后端 `control/sessions/launch/ccm/plan.rs`（前端那份 `remote-launch.ts` 删了）；\
sid 派生那一族随 `R55`「要是可读的名字 / 不要id」整条退役了。"
    );
}
