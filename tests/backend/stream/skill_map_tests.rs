//! 常驻 `ccm` 那一份 skill 的功能地图段，与各功能登的单开 skill。
//!
//! 地图段由登记处现打（`registry::feature_map`）：仓里那一份照编进来的全部打，与它逐字比（金样那一套：不等 ⇒ 现打的落 `.build/golden/`、红，
//! 对过后 `bash tests/scripts/bless-golden.sh` 拷回）；段外一字不动。装整套时交的那一份照这台开着的现打（`registry::resident_for`）。
//! 另钉：`src/shared/` 底下每份 SKILL.md 都是登过的（常驻那一份或某功能 `skills` 的 `dir`），头里 `name` == `Skill.name`。

use super::registry::FEATURES;
use super::registry::{feature_map, resident_for, with_map, MAP_CLOSE, MAP_OPEN};
use super::registry::{Audience, AUDIENCE, CARDLESS};
use crate::wire::spec::Skill;

/// 常驻那一份：登记处交的整套的头一份。
fn ccm() -> &'static Skill {
    all()[0]
}

/// 换掉一份文本里的地图段（照编进来的全部；段外一字不动）。没有段 ⇒ 红。
fn regenerate(text: &str) -> String {
    with_map(text, FEATURES)
        .unwrap_or_else(|| panic!("常驻那一份里没有完整的地图段（`{MAP_OPEN}` … `{MAP_CLOSE}`）"))
}

/// 一份 skill 里那一份文件的字。
fn text_of(s: &Skill, rel: &str) -> String {
    let (_, b) = s
        .files
        .iter()
        .find(|(r, _)| *r == rel)
        .unwrap_or_else(|| panic!("`{}` 里没有 {rel}", s.name));
    String::from_utf8(b.to_vec()).expect("utf-8")
}

/// 装整套时交的常驻那一份照开着的现打：关了 screens ⇒ 地图里没有它那一行，别的照旧；全开 ⇒ 与仓里那一份逐字一样。
/// 两种都只内嵌 `SKILL.md`（`<插件>.md` 是协议参考，不随 skill 装）。
#[test]
fn the_installed_resident_carries_only_the_plugins_that_are_on() {
    let on: Vec<crate::wire::spec::Feature> = FEATURES
        .iter()
        .filter(|f| f.name != "screens")
        .copied()
        .collect();
    assert!(
        on.len() + 1 == FEATURES.len(),
        "编进来的里没有 screens —— 本条在空转"
    );
    let r = resident_for(&on);
    let names: Vec<&str> = r.files.iter().map(|(p, _)| *p).collect();
    assert_eq!(names, ["SKILL.md"], "常驻那一份只内嵌 SKILL.md");
    let map = text_of(r, "SKILL.md");
    assert!(!map.contains("| `screens` |"), "{map}");
    assert!(map.contains("| `sessions` |"), "{map}");
    assert_eq!(
        map,
        with_map(&map, &on).unwrap(),
        "地图段就是照开着的现打的那一段"
    );

    let full = resident_for(FEATURES);
    let repo = guard_core::addr::repo_root().join(full.dir);
    for (rel, bytes) in full.files {
        let disk = std::fs::read(repo.join(rel)).unwrap_or_else(|e| panic!("读不出 {rel}：{e}"));
        assert!(*bytes == disk.as_slice(), "全开时 {rel} 与仓里那一份不一样");
    }
    assert!(
        feature_map(FEATURES).starts_with(MAP_OPEN)
            && feature_map(FEATURES).trim_end().ends_with(MAP_CLOSE)
    );
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(guard_core::addr::repo_root().join(rel))
        .unwrap_or_else(|e| panic!("读不出 {rel}：{e}"))
}

#[test]
fn the_feature_map_is_what_the_registry_generates() {
    let rel = format!("{}/SKILL.md", ccm().dir);
    let fresh = regenerate(&read(&rel));
    if let Some(e) = crate::golden::mismatch(&rel, &fresh) {
        panic!("功能地图与登记处现打的不一致：{e}");
    }
}

/// 量具自检：只换段内、段外一字不动；重打一遍不变。
#[test]
fn the_map_generator_rewrites_only_inside_the_markers() {
    let text = format!("头\n{MAP_OPEN}（旧） -->\n旧的\n{MAP_CLOSE}\n尾\n");
    // 夹具是上面现拼的一段字，不是盘上那份（盘上那份由上一条对金样）。
    let made = regenerate(&text);
    assert!(made.starts_with("头\n") && made.ends_with(&format!("{MAP_CLOSE}\n尾\n")));
    assert!(!made.contains("旧的"));
    for f in FEATURES {
        assert!(made.contains(&format!("| `{}` |", f.name)), "{made}");
    }
    assert_eq!(regenerate(&made), made, "重打一遍不变");
}

/// SKILL.md 头里那一格 `name:`。
fn front_name(text: &str) -> Option<&str> {
    /// Markdown 头（YAML front matter）的开栏：文件第一行 `---`
    const FRONT_OPEN: &str = "---\n";
    /// 头的收栏：另起一行的 `---`
    const FRONT_CLOSE: &str = "\n---";
    let body = text.strip_prefix(FRONT_OPEN)?;
    let head = &body[..body.find(FRONT_CLOSE)?];
    head.lines()
        .find_map(|l| l.strip_prefix("name:"))
        .map(str::trim)
}

/// 登过的全部：登记处交给资产包的整套（只取这一处）。
fn all() -> Vec<&'static Skill> {
    super::registry::skills()
}

#[test]
fn every_skill_in_shared_is_registered_under_its_own_name() {
    let root = guard_core::addr::repo_root();
    let shared = root.join("src/shared");
    let mut on_disk: Vec<String> = guard_core::scan_tree!(&shared, &["md"])
        .into_iter()
        .filter(|(p, _)| p.file_name().is_some_and(|n| n == "SKILL.md"))
        .map(|(p, _)| {
            p.parent()
                .unwrap()
                .strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();
    on_disk.sort();
    let mut registered: Vec<String> = all().iter().map(|s| s.dir.to_string()).collect();
    registered.sort();
    assert_eq!(
        on_disk, registered,
        "`src/shared/` 底下的 SKILL.md 与登过的（常驻那一份 ＋ 各功能 `skills`）不两向相等 —— 旧住址留着，或新的没登"
    );
    assert!(registered.len() >= 4, "登过的不足 4 份 —— 本断言在空转");
    for s in all() {
        let text = read(&format!("{}/SKILL.md", s.dir));
        assert_eq!(
            front_name(&text),
            Some(s.name),
            "{}/SKILL.md 头里的 name 不是登的那个名字",
            s.dir
        );
    }
}

/// 名字的值域：`ccm` 打头，或等于 cc-bus 的入口名（足迹申报的落点照它写）；一功能一句话不空；名字不重。
#[test]
fn skill_names_and_summaries_stay_in_their_range() {
    let mut seen = std::collections::BTreeSet::new();
    for s in all() {
        // 装之前逐文件比照 1 MiB 的读口读（`ccm_skill` 的「看一眼」）：内嵌的每一份都得比它小，超了就永远判「要写」。
        for (rel, bytes) in s.files {
            assert!(bytes.len() < 1024 * 1024, "{}/{rel} 超过 1 MiB", s.name);
        }
        assert!(
            s.name.starts_with("ccm") || s.name == crate::control::bus::hooks::PROGRAM,
            "`{}` 不在值域里（`ccm` 打头，或 cc-bus 的入口名）",
            s.name
        );
        assert!(seen.insert(s.name), "`{}` 登了两次", s.name);
        assert!(
            !crate::control::machines::ccm_skill::RETIRED.contains(&s.name),
            "`{}` 是退役的旧名",
            s.name
        );
    }
    for f in FEATURES {
        assert!(!f.summary.trim().is_empty(), "`{}` 没有一句话", f.name);
    }
}

/// 整套：头一份是常驻那一份（名字 `RESIDENT_SKILL`），后面依次是 `FEATURES` 各功能 `skills` 登的。
#[test]
fn the_set_is_the_resident_one_then_every_registered_skill() {
    let names: Vec<&str> = all().iter().map(|s| s.name).collect();
    let want: Vec<&str> = std::iter::once(crate::wire::spec::RESIDENT_SKILL)
        .chain(FEATURES.iter().flat_map(|f| f.skills).map(|s| s.name))
        .collect();
    assert_eq!(names, want);
    assert!(want.len() >= 4, "整套不足 4 份 —— 本断言在空转");
}

/// screens 单开的那一份（ccm-screens）在整套里（名单与先后归上一条）。
#[test]
fn the_set_carries_ccm_screens() {
    assert!(all().iter().any(|s| s.name == "ccm-screens"));
}

/// 常驻那一份只内嵌 `SKILL.md`：各插件的命令参考 `<插件>.md` 是协议参考（界面专用的命令也在里面），住同一目录、不随 skill 装。
#[test]
fn the_resident_skill_embeds_only_its_skill_md() {
    let got: Vec<&str> = ccm().files.iter().map(|(r, _)| *r).collect();
    assert_eq!(got, ["SKILL.md"], "常驻 ccm 的内嵌清单不止 SKILL.md");
}

/// 常驻那一份的目录里，不随 skill 装的协议参考：编进来的每个插件一份 `<插件>.md`。
fn protocol_references() -> Vec<String> {
    FEATURES.iter().map(|f| format!("{}.md", f.name)).collect()
}

/// 每一份的内嵌清单必须与它的源目录**逐文件两向对得上**：少一个 ⇒ 装出去的是缺件的 skill（比不装更糟）；
/// 多一个（源目录里已经没有）⇒ 幽灵条目。常驻那一份的目录里另住着协议参考（[`protocol_references`]），不算它的件。
#[test]
fn every_skill_embeds_exactly_its_source_dir() {
    let repo = guard_core::addr::repo_root();
    for s in all() {
        let root = repo.join(s.dir);
        let refs = if s.name == crate::wire::spec::RESIDENT_SKILL {
            protocol_references()
        } else {
            Vec::new()
        };
        // 空列表 = 不筛扩展名（cc-bus 的入口 `cc-bus` 没有扩展名）。
        let mut on_disk: Vec<String> = guard_core::scan_tree!(&root, &[])
            .into_iter()
            .map(|(p, _)| {
                p.strip_prefix(&root)
                    .unwrap_or(&p)
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .filter(|rel| !refs.contains(rel))
            .collect();
        on_disk.sort();
        let mut embedded: Vec<String> = s.files.iter().map(|(r, _)| r.to_string()).collect();
        embedded.sort();
        assert_eq!(
            embedded, on_disk,
            "`{}` 的内嵌清单与 `{}/` 对不上 —— 加了文件就要登进它的 `files`",
            s.name, s.dir
        );
    }
}

/// cc-bus 那一份命令面只有一个入口 `cc-bus`：装出去的 `scripts/` 里不带 `.sh` 的只有它 · 安装脚本链进 PATH 的只有它 ·
/// 老名字（`cc-send` 那一族）一个不留 · 不装示例配置。
#[test]
fn the_cc_bus_manifest_carries_one_entry_and_no_old_names() {
    let files = all()
        .into_iter()
        .find(|s| s.name == crate::control::bus::hooks::PROGRAM)
        .expect("cc-bus 那一份没登")
        .files;
    let mut entries: Vec<&str> = files
        .iter()
        .filter_map(|(rel, _)| rel.strip_prefix("scripts/"))
        .filter(|s| !s.ends_with(".sh"))
        .collect();
    entries.sort_unstable();
    assert_eq!(entries, ["cc-bus"], "装出去的命令不止一个入口");
    let mut verbs: Vec<&str> = files
        .iter()
        .filter_map(|(rel, _)| rel.strip_prefix("scripts/cc-bus-")?.strip_suffix(".sh"))
        .filter(|v| !v.starts_with("agent") && *v != "lib" && *v != "install")
        .collect();
    verbs.sort_unstable();
    assert_eq!(
        verbs,
        [
            "commit",
            "list",
            "log",
            "peek",
            "send",
            "stop-hook",
            "unread",
            "whoami"
        ],
        "各动词的本体（`recv` 是入口里 peek 接 commit，不单出一份）"
    );
    for old in [
        "cc-send",
        "cc-recv",
        "cc-peek",
        "cc-commit",
        "cc-list",
        "cc-log",
        "cc-whoami",
        "cc-bus-stop-hook",
    ] {
        assert!(
            !files
                .iter()
                .any(|(rel, _)| *rel == format!("scripts/{old}")),
            "老名字 {old} 还在装口单子里"
        );
    }
    assert!(
        !files.iter().any(|(rel, _)| rel.starts_with("examples/")),
        "装出去了示例配置"
    );
    let install = include_str!("../../../src/shared/bus/scripts/cc-bus-install.sh");
    let links: Vec<&str> = install
        .lines()
        .filter(|l| l.trim_start().starts_with("ln "))
        .collect();
    assert_eq!(
        links,
        [r#"ln -sfn "$SRC/cc-bus" "$dst""#],
        "安装脚本链进 PATH 的只该有入口那一条"
    );
}

/// 一份 skill 里内嵌的每份 `.md`（相对路径 · 正文）。
fn md_texts(s: &Skill) -> Vec<(&'static str, String)> {
    s.files
        .iter()
        .filter(|(rel, _)| rel.ends_with(".md"))
        .map(|(rel, b)| (*rel, String::from_utf8(b.to_vec()).expect("utf-8")))
        .collect()
}

/// 正文里点名的 skill：`skill \`名\`` 与 `\`名\` skill` 两种写法里的名。
fn named_skills(text: &str) -> Vec<String> {
    /// Markdown 正文里点名的前一种写法：`skill` 后接反引号开头的名
    const NAMED_AFTER: &str = "skill `";
    let mut out = Vec::new();
    for rest in text.split(NAMED_AFTER).skip(1) {
        if let Some(end) = rest.find('`') {
            out.push(rest[..end].to_string());
        }
    }
    let mut from = 0;
    while let Some(i) = text[from..].find("` skill") {
        let end = from + i;
        if let Some(start) = text[..end].rfind('`') {
            out.push(text[start + 1..end].to_string());
        }
        from = end + 1;
    }
    out
}

/// 点名的里是退役旧名的那几个。
fn retired_named(text: &str) -> Vec<String> {
    named_skills(text)
        .into_iter()
        .filter(|n| crate::control::machines::ccm_skill::RETIRED.contains(&n.as_str()))
        .collect()
}

/// 装出去的正文不点退役的旧名：新装的机器上没有它，留着旧目录的机器会读到旧版。
#[test]
fn no_installed_skill_names_a_retired_skill() {
    let mut named = 0;
    for s in all() {
        for (rel, text) in md_texts(s) {
            named += named_skills(&text).len();
            assert_eq!(
                retired_named(&text),
                Vec::<String>::new(),
                "{}/{rel} 点名了退役的旧名",
                s.name
            );
        }
    }
    assert!(named > 0, "整套里一个点名的 skill 都没认出 —— 本条在空转");
}

/// 量具自检：两种写法里的旧名都认得出。
#[test]
fn the_retired_name_gauge_catches_both_spellings() {
    let sample =
        "轮换另一份 skill `rotation` 讲全；开窗见 `quota-warm` skill；`ccm-rotation` skill 照旧。";
    assert_eq!(retired_named(sample), ["rotation", "quota-warm"]);
}

/// 装出去的每份文字（说明 · 脚本 · 积木库）不提开发调度：用户那边没有它。
#[test]
fn no_installed_skill_mentions_devsched() {
    let mut seen = 0;
    for s in all() {
        for (rel, b) in s.files {
            let Ok(text) = std::str::from_utf8(b) else {
                continue;
            };
            seen += 1;
            for word in ["devsched", "开发调度"] {
                assert!(
                    !text.contains(word),
                    "{}/{rel} 提了开发调度（{word}），装到用户那边没有它",
                    s.name
                );
            }
        }
    }
    assert!(seen > 4, "整套里读得出字的文件不足 5 份 —— 本条在空转");
}

/// 开窗那一句（`quota-read` 每号 `warm.text`）用到的文案键：照写它的那一处（`warm_of`）现取。
fn warm_text_keys() -> Vec<String> {
    let src = read("src/backend/faces/accounts/quota/quota_rows.rs");
    let at = src
        .find("fn warm_of(")
        .expect("quota_rows.rs 里没有 warm_of");
    let body = &src[at..];
    /// Rust 顶格函数的收尾：另起一行、顶格的 `}`
    const RUST_FN_END: &str = "\n}\n";
    let body = &body[..body.find(RUST_FN_END).expect("warm_of 没有收尾")];
    let mut keys: Vec<String> = body
        .split("copy_text(")
        .skip(1)
        .filter_map(|r| {
            let r = r.trim_start().strip_prefix('"')?;
            Some(r[..r.find('"')?].to_string())
        })
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

/// 文案表里那个键的中文。
fn zh_of(key: &str) -> String {
    let dir = guard_core::addr::repo_root().join("src/shared/copy/table");
    for (path, _) in guard_core::scan_tree!(&dir, &["json"]) {
        let v: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("读不出 {path:?}：{e}")),
        )
        .unwrap_or_else(|e| panic!("{path:?} 不是 JSON：{e}"));
        if let Some(zh) = v["entries"][key]["zh"].as_str() {
            return zh.to_string();
        }
    }
    panic!("文案表里没有 {key}")
}

/// 正文里原样写出的界面字（那一句去掉参数后的头一截）：至少四个字的在哪都算；两三个字的（`5h` · `被拒` · `无限额`）
/// 平常话里也说，只认反引号括起来的。
fn copied_ui_words(text: &str, keys: &[String]) -> Vec<String> {
    keys.iter()
        .map(|k| zh_of(k))
        .filter_map(|zh| {
            let head = zh.split('{').next().unwrap_or("").trim_end().to_string();
            (head.chars().count() >= 2).then_some(head)
        })
        .filter(|head| {
            if head.chars().count() >= 4 {
                text.contains(head.as_str())
            } else {
                text.contains(&format!("`{head}"))
            }
        })
        .collect()
}

/// ccm-quota 不抄开窗那一句的界面字（文案只住一张表），照 `warm.text` 说。
#[test]
fn the_quota_skill_points_at_warm_text_instead_of_copying_it() {
    let keys = warm_text_keys();
    assert!(
        keys.len() >= 8,
        "warm_of 里认出的文案键不足 8 个 —— 本条在空转：{keys:?}"
    );
    let text = read("src/shared/accounts/quota/SKILL.md");
    assert_eq!(
        copied_ui_words(&text, &keys),
        Vec::<String>::new(),
        "ccm-quota 的 SKILL.md 抄了开窗那一句的界面字"
    );
    assert!(
        guard_core::contains_word(&text, "warm.text"),
        "ccm-quota 的 SKILL.md 没说照 `warm.text`"
    );
}

/// 量具自检：抄了那几个字的样本认得出。
#[test]
fn the_ui_word_gauge_catches_a_copied_line() {
    let keys = warm_text_keys();
    let sample = format!("说明是 `{}`。", zh_of("acct.warm.unseen"));
    assert!(!copied_ui_words(&sample, &keys).is_empty(), "{sample}");
    let bare = format!("claude/personal: {} ⇒ 发了", zh_of("acct.warm.unseen"));
    assert!(
        !copied_ui_words(&bare, &keys).is_empty(),
        "不带反引号的：{bare}"
    );
    let short = format!("`{}`", zh_of("acct.row.over"));
    assert!(
        !copied_ui_words(&short, &keys).is_empty(),
        "短的带反引号：{short}"
    );
}

// ───────────────────────── 去处表与命令卡片 ─────────────────────────

/// 卡片段的开头一行（前缀；括号里那半句写给读的人）。
const CARDS_OPEN: &str = "<!-- 命令卡片";
/// 卡片段的收尾一行。
const CARDS_CLOSE: &str = "<!-- /命令卡片 -->";
/// 头一行里写给读的人的那半句。
const CARDS_NOTE: &str = "生成物：由登记处的去处表 `AUDIENCE` 与登记行生成，勿手改；重新生成见 `tests/backend/stream/skill_map_tests.rs`";

/// 编进来的全部帧命令（照 `FEATURES` 的先后）。
fn commands() -> Vec<&'static crate::wire::spec::CommandSpec> {
    super::registry::commands_in(FEATURES).collect()
}

/// 归 `skill` 的那几条（照 `FEATURES` 的先后）。
fn commands_of(skill: &str) -> Vec<&'static crate::wire::spec::CommandSpec> {
    commands()
        .into_iter()
        .filter(|c| matches!(super::registry::audience_of(c.name), Some(Audience::Skill(s)) if s == skill))
        .collect()
}

/// 登记表里每条帧命令在去处表里恰好一行；表里没有登记表外的名字。
#[test]
fn every_command_has_exactly_one_audience() {
    let mut seen: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for (_, names) in AUDIENCE {
        for n in *names {
            *seen.entry(*n).or_default() += 1;
        }
    }
    let registered: std::collections::BTreeSet<&str> = commands().iter().map(|c| c.name).collect();
    let twice: Vec<&str> = seen
        .iter()
        .filter(|(_, c)| **c > 1)
        .map(|(n, _)| *n)
        .collect();
    let missing: Vec<&str> = registered
        .iter()
        .filter(|n| !seen.contains_key(*n))
        .copied()
        .collect();
    let extra: Vec<&str> = seen
        .keys()
        .filter(|n| !registered.contains(*n))
        .copied()
        .collect();
    assert!(
        twice.is_empty() && missing.is_empty() && extra.is_empty(),
        "去处表与登记表不一一对上：登了两次 {twice:?} · 没标 {missing:?} · 登记表里没有 {extra:?}"
    );
    assert!(registered.len() >= 200, "登记表不足 200 条 —— 本条在空转");
    for c in commands() {
        assert_eq!(
            super::registry::for_agent(c.name),
            matches!(
                super::registry::audience_of(c.name),
                Some(Audience::Skill(_))
            ),
            "`{}`",
            c.name
        );
    }
}

/// 去处表点的 skill 与免卡片段的那几份都在整套里。
#[test]
fn every_audience_names_a_registered_skill() {
    let names: Vec<&str> = all().iter().map(|s| s.name).collect();
    let mut skills = 0;
    for (a, _) in AUDIENCE {
        if let Audience::Skill(n) = a {
            skills += 1;
            assert!(names.contains(n), "去处表点了 `{n}`，整套里没有");
        }
    }
    assert!(skills >= 8, "去处表里不足 8 份 skill —— 本条在空转");
    for (n, why) in CARDLESS {
        assert!(names.contains(n), "`CARDLESS` 点了 `{n}`，整套里没有");
        assert!(!why.trim().is_empty(), "`CARDLESS` 里 `{n}` 没写为什么");
    }
}

/// 卡片上生成器自己写的字（写入语义 · 参数 · 只在流上 · 头一行说明）与协议参考用同一套标准用语。
#[test]
fn the_card_words_use_standard_terms() {
    use crate::wire::spec::Write;
    let mut texts: Vec<String> = [
        Some(Write::Read),
        Some(Write::Target),
        Some(Write::Cas("ifRev")),
        Some(Write::Keyed("id")),
        Some(Write::Action),
        None,
    ]
    .into_iter()
    .map(tier_of)
    .collect();
    texts.push(CARDS_NOTE.to_string());
    for spec in crate::stream::inbound::registry::FEATURES
        .iter()
        .flat_map(|f| f.commands.iter())
    {
        let c = card(spec);
        // 一句话来自登记处（另有判据），这里只看卡片自己的字：命令名后、一句话前，与一句话之后。
        let head = &c[..c.find('：').unwrap_or(c.len())];
        let tail = &c[c
            .find(spec.summary.trim_end_matches('。'))
            .map_or(0, |i| i + spec.summary.trim_end_matches('。').len())..];
        texts.push(format!("{head} …… {tail}"));
    }
    let internal = [
        "目标态",
        "条件写（",
        "带键",
        "写法",
        "入参",
        "不收",
        "可挑",
        "只在流上",
        "现打",
        "重打",
    ];
    let hits: Vec<String> = texts
        .iter()
        .flat_map(|t| {
            internal
                .iter()
                .filter(|w| t.contains(**w))
                .map(move |w| format!("「{w}」 —— {t}"))
        })
        .collect();
    assert!(
        hits.is_empty(),
        "卡片模板里还有内部说法：\n{}",
        hits.join("\n")
    );
}

/// 写入语义那一格的读法（与协议参考 `protocol_doc_gen::write_of` 同一套词）。
fn tier_of(w: Option<crate::wire::spec::Write>) -> String {
    use crate::wire::spec::Write;
    match w {
        Some(Write::Read) => "只读".to_string(),
        Some(Write::Target) => "幂等".to_string(),
        Some(Write::Cas(f)) => format!("条件写入（`{f}`）"),
        Some(Write::Keyed(f)) => format!("带幂等键（`{f}`）"),
        Some(Write::Action) => "动作".to_string(),
        None => "写入语义未登记".to_string(),
    }
}

/// 一份 TS 声明 `type X = …;` 的右边：去掉注释、空白并成一格。
fn decl_body(decl: &str) -> String {
    /// TS 块注释的开与收
    const TS_BLOCK_OPEN: &str = "/*";
    const TS_BLOCK_CLOSE: &str = "*/";
    let mut s = String::new();
    let mut rest = decl;
    while let Some(i) = rest.find(TS_BLOCK_OPEN) {
        s.push_str(&rest[..i]);
        rest = rest[i..]
            .find(TS_BLOCK_CLOSE)
            .map_or("", |j| &rest[i + j + TS_BLOCK_CLOSE.len()..]);
    }
    s.push_str(rest);
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let s = s.split_once(" = ").map_or(s.as_str(), |(_, b)| b).trim();
    s.trim_end_matches(';')
        .trim()
        .replace(", }", " }")
        .replace("Record<symbol, never>", "{}")
}

/// 一个 TS 类型照 `decls` 内联成一行：具名类型换成它的右边（含 `|` 的加括号；最多四层，再深的留名字）。
fn inline(ty: &str, decls: &[(String, String)], depth: usize) -> String {
    let mut out = String::new();
    let mut chars = ty.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c == '"' {
            out.push(c);
            for (_, d) in chars.by_ref() {
                out.push(d);
                if d == '"' {
                    break;
                }
            }
            continue;
        }
        if !(c.is_ascii_alphabetic() || c == '_') {
            out.push(c);
            continue;
        }
        let mut end = i + c.len_utf8();
        while let Some(&(j, d)) = chars.peek() {
            if d.is_ascii_alphanumeric() || d == '_' {
                end = j + d.len_utf8();
                chars.next();
            } else {
                break;
            }
        }
        let word = &ty[i..end];
        match decls.iter().find(|(n, _)| n == word) {
            Some((_, decl)) if depth < 4 => {
                let body = inline(&decl_body(decl), decls, depth + 1);
                /// TS 联合类型的分隔（`decl_body` 已把空白并成一格）
                const TS_UNION: &str = " | ";
                if body.contains(TS_UNION) {
                    out.push_str(&format!("({body})"));
                } else {
                    out.push_str(&body);
                }
            }
            _ => out.push_str(word),
        }
    }
    out
}

/// 入参那一格的一行写法：入参本身是具名类型 ⇒ 直接写它的右边（外面不加括号），里面的具名类型照 [`inline`] 内联。
fn one_line(req: &str, decls: &[(String, String)]) -> String {
    match decls.iter().find(|(n, _)| n == req) {
        Some((_, decl)) => inline(&decl_body(decl), decls, 1),
        None => inline(req, decls, 0),
    }
}

/// 一条命令的卡片：命令名 · 读写档 · 只在流上的标出来：一句话。入参一行写法 · `--view` 可挑的成品。
fn card(c: &crate::wire::spec::CommandSpec) -> String {
    let stream = if crate::stream::cli::cli_exposed(c) {
        ""
    } else {
        " · 仅在流上可用"
    };
    let args = if c.takes_input {
        let shape = c.run.shape();
        format!("请求参数 `{}`", one_line(&shape.req, &shape.decls))
    } else {
        "无参数".to_string()
    };
    let mut products: Vec<&str> = c.places.iter().map(|(_, p)| *p).collect();
    products.dedup();
    let view = if products.is_empty() {
        String::new()
    } else {
        let p: Vec<String> = products.iter().map(|p| format!("`{p}`")).collect();
        format!("。`--view` 可选：{}", p.join(" · "))
    };
    format!(
        "- `{}` · {}{stream}：{}。{args}{view}\n",
        c.name,
        tier_of(c.write),
        c.summary.trim_end_matches('。')
    )
}

/// 归 `skill` 的命令卡片段（含头尾两行）：照 `FEATURES` 的先后一条一行。
fn cards(skill: &str) -> String {
    let mut s = format!("{CARDS_OPEN}（{CARDS_NOTE}） -->\n");
    for c in commands_of(skill) {
        s.push_str(&card(c));
    }
    s.push_str(CARDS_CLOSE);
    s.push('\n');
    s
}

/// 换掉一份文本里的卡片段（照 `skill` 现打，段外一字不动）；没有完整的段 ⇒ `None`。
fn with_cards(text: &str, skill: &str) -> Option<String> {
    let start = text.find(CARDS_OPEN)?;
    let end = start + text[start..].find(CARDS_CLOSE)? + CARDS_CLOSE.len();
    let end = if text[end..].starts_with('\n') {
        end + 1
    } else {
        end
    };
    Some(format!(
        "{}{}{}",
        &text[..start],
        cards(skill),
        &text[end..]
    ))
}

/// 整套里每份：归它的命令不空、又不在 `CARDLESS` ⇒ 恰好一段卡片段，与现打的逐字相等（金样那一套）；否则没有卡片段。
/// 界面专用的命令只能归 `NoSkill`，所以不出现在任何一段里。
#[test]
fn the_command_cards_are_what_the_audience_table_generates() {
    let mut red = Vec::new();
    let mut sections = 0;
    for s in all() {
        let rel = format!("{}/SKILL.md", s.dir);
        let text = read(&rel);
        let want = !commands_of(s.name).is_empty() && !CARDLESS.iter().any(|(n, _)| *n == s.name);
        let n = text.matches(CARDS_OPEN).count();
        if n != usize::from(want) {
            red.push(format!(
                "{rel}：卡片段 {n} 段，该有 {} 段",
                usize::from(want)
            ));
            continue;
        }
        if !want {
            continue;
        }
        sections += 1;
        let fresh = with_cards(&text, s.name)
            .unwrap_or_else(|| panic!("{rel} 的卡片段没有收尾的 `{CARDS_CLOSE}`"));
        if let Some(e) = crate::golden::mismatch(&rel, &fresh) {
            red.push(format!("卡片段与去处表现打的不一致：{e}"));
        }
    }
    assert!(sections >= 8, "带卡片段的不足 8 份 —— 本条在空转");
    assert!(red.is_empty(), "{}", red.join("\n"));
}

/// 量具自检：只换段内、段外一字不动；重打一遍不变；卡片照登记行写（档位 · 只在流上 · 入参内联）。
#[test]
fn the_card_generator_rewrites_only_inside_the_markers() {
    let text = format!("头\n{CARDS_OPEN}（旧） -->\n旧的\n{CARDS_CLOSE}\n尾\n");
    let made = with_cards(&text, "ccm-quota").unwrap();
    assert!(made.starts_with("头\n") && made.ends_with(&format!("{CARDS_CLOSE}\n尾\n")));
    assert!(!made.contains("旧的"));
    assert!(made.contains("- `quota-read` · 只读："), "{made}");
    assert!(
        made.contains("- `quota-warm` · 动作 · 仅在流上可用："),
        "{made}"
    );
    assert!(
        made.contains("请求参数 `{ sid: string, account: string }`"),
        "rotation-use-now 的入参没内联成一行：{made}"
    );
    assert!(
        !made.contains("`rotation-try`"),
        "归 ccm-rotation 的进了 ccm-quota：{made}"
    );
    assert_eq!(
        with_cards(&made, "ccm-quota").unwrap(),
        made,
        "重打一遍不变"
    );
    let decls = vec![
        ("A".to_string(), "type A = { b: B, };".to_string()),
        (
            "B".to_string(),
            "type B = \n/** 注释 */\n\"x\" | { c: number, };".to_string(),
        ),
    ];
    assert_eq!(one_line("A", &decls), "{ b: (\"x\" | { c: number }) }");
    assert_eq!(one_line("B", &decls), "\"x\" | { c: number }");
}

/// 整套里每份 `SKILL.md` 不超过 500 行。
#[test]
fn every_skill_md_stays_within_500_lines() {
    for s in all() {
        let rel = format!("{}/SKILL.md", s.dir);
        let n = read(&rel).lines().count();
        assert!(n <= 500, "{rel} 有 {n} 行，超过 500");
    }
}
