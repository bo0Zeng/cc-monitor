//! 带键的处理器经结局簿进出：登记处每一行 `.keyed("…")`，它登的那个处理器类型所在的那份文件，生产段必须经 `outcome::enter`。
//! 还没迁的列在 [`NOT_YET`]（两向核：表里的确实还没经它，迁了就得删那一行）。
//! 认登记行按词走（标识符 · 单个标点），不在语料上拿字面量去够。

/// 还没经结局簿的带键命令：处理器类型名（迁过来就删那一行）。每一行一句为什么还迁不动。
const NOT_YET: &[&str] = &[
    // 异步档，凭条要跨 await（本机收进收件箱 · 别台经常驻流那一跳）：Windows 那一臂的锁归线程，跨 await 换了线程放不掉。
    "BusSendCmd",
    // 异步档，一组跑很久、凭条跨 await：同上。
    "FilesBatchRun",
    // 那份账（`.ccm-attach/.keys`）住会话工作目录、经 `Face` 写：结局簿还只有数据目录一个落点，先得给它加第二个落点。
    "SessionAttachmentCommit",
];

/// 切成词：一个标识符（字母 · 数字 · `_`）一个词，别的非空白字符一个一个词。
fn words(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    for c in src.chars() {
        if c.is_alphanumeric() || c == '_' {
            word.push(c);
            continue;
        }
        if !word.is_empty() {
            out.push(std::mem::take(&mut word));
        }
        if !c.is_whitespace() {
            out.push(c.to_string());
        }
    }
    if !word.is_empty() {
        out.push(word);
    }
    out
}

/// 一份登记处文件里每一行 `.keyed(` 登的那个处理器（类型路径的各段，如 `crate · control · bus · wire · BusSendCmd`）：
/// 取它前面最近一处 `::<…>` 里的那个类型。
fn keyed_handlers(src: &str) -> Vec<Vec<String>> {
    registered(src)
        .into_iter()
        .filter(|(_, write)| write == "keyed")
        .map(|(segs, _)| segs)
        .collect()
}

/// 一份登记处文件里每一行写法那一格（`keyed` · `reads` · `target` · `cas` · `action`）与它登的那个处理器（认不出 ⇒ 空的）。
fn registered(src: &str) -> Vec<(Vec<String>, String)> {
    let w = words(src);
    let at = |i: usize| w.get(i).map(String::as_str);
    let mut last: Option<Vec<String>> = None;
    let mut out = Vec::new();
    let mut i = 0;
    while i < w.len() {
        if at(i) == Some(":") && at(i + 1) == Some(":") && at(i + 2) == Some("<") {
            let mut segs = Vec::new();
            let mut j = i + 3;
            while j < w.len() && at(j) != Some(">") {
                if at(j) != Some(":") {
                    segs.push(w[j].clone());
                }
                j += 1;
            }
            last = Some(segs);
            i = j;
            continue;
        }
        // 写法那一格收尾一行：带键的取走它的处理器，别的写法把手上那一个放下（下一行没有类型参数就认不出，不认到上一行头上）。
        if at(i) == Some(".")
            && at(i + 2) == Some("(")
            && matches!(
                at(i + 1),
                Some("keyed" | "reads" | "target" | "cas" | "action")
            )
        {
            let segs = last.take();
            out.push((segs.unwrap_or_default(), w[i + 1].clone()));
        }
        i += 1;
    }
    out
}

/// `crate · a · b · c · Type` ⇒ 它住的那份文件（`src/backend/a/b/c.rs` 或 `…/c/mod.rs`）。
fn file_of(root: &std::path::Path, segs: &[String]) -> Option<std::path::PathBuf> {
    let module = segs.get(1..segs.len().checked_sub(1)?)?;
    let base = root.join("src/backend").join(module.join("/"));
    [base.with_extension("rs"), base.join("mod.rs")]
        .into_iter()
        .find(|p| p.is_file())
}

#[test]
fn every_keyed_handler_goes_through_the_outcome_book() {
    let root = guard_core::addr::repo_root();
    let reg = root.join("src/backend/stream/inbound/registry");
    let mut found = Vec::new();
    for (p, src) in guard_core::scan_tree!(&reg, &["rs"]) {
        for segs in keyed_handlers(&guard_core::production_code(&src)) {
            found.push((p.display().to_string(), segs));
        }
    }
    // 抽取器自检：每一处 `.keyed(` 交一条（认不出它前面那个类型的交空的）——空的红；整份认出的不到待迁那几条也红。
    assert!(
        found.len() >= NOT_YET.len() && found.iter().all(|(_, s)| s.len() >= 2),
        "登记处认出的带键行（{found:?}）有认不出类型的，或比待迁那几条还少 —— 抽取坏了"
    );
    let mut missing = Vec::new();
    let mut stale = Vec::new();
    let mut names = Vec::new();
    for (reg_file, segs) in &found {
        let name = segs.last().cloned().unwrap_or_default();
        let file = file_of(&root, segs).unwrap_or_else(|| {
            panic!("{reg_file} 登的 `{}` 找不到它住的那份文件", segs.join("::"))
        });
        let src = std::fs::read_to_string(&file).expect("读处理器那一份");
        let prod = words(&guard_core::production_code(&src));
        // 进门：调了 `outcome::enter(…)` / `outcome::enter::<…>(…)`（只 `use` 不算）；出门：凭条说了 `.done(` 或 `.failed(`。
        // 粒度是处理器所在的那份文件：同一份里两个带键处理器，迁了一个、另一个跟着算迁了（这一份判据认不出）。
        let entered = prod
            .windows(5)
            .any(|w| w[..4] == ["outcome", ":", ":", "enter"] && (w[4] == "(" || w[4] == ":"));
        let settled = prod
            .windows(3)
            .any(|w| w[0] == "." && (w[1] == "done" || w[1] == "failed") && w[2] == "(");
        let through = entered && settled;
        match (through, NOT_YET.contains(&name.as_str())) {
            (false, false) => missing.push(format!("{name}（{}）", file.display())),
            (true, true) => stale.push(name.clone()),
            _ => {}
        }
        names.push(name);
    }
    let gone: Vec<&&str> = NOT_YET
        .iter()
        .filter(|n| !names.iter().any(|m| m == **n))
        .collect();
    assert!(
        missing.is_empty(),
        "这几条带键命令的处理器没经结局簿（`outcome::enter` 进门、凭条 `done` 出门）：{missing:?}"
    );
    assert!(
        stale.is_empty() && gone.is_empty(),
        "「待迁」表过期：已经经结局簿的 {stale:?} · 登记处已不带键的 {gone:?} —— 删掉那几行"
    );
}

/// 按编号问结局那一条登在命令表里（不然 `hello.commands` 里没有它，按名字调回 `unknown_command`），写法是读、只登一回。
#[test]
fn the_outcome_command_is_registered_as_a_read() {
    let root = guard_core::addr::repo_root();
    let reg = root.join("src/backend/stream/inbound/registry");
    let mut writes = Vec::new();
    for (_, src) in guard_core::scan_tree!(&reg, &["rs"]) {
        for (segs, write) in registered(&guard_core::production_code(&src)) {
            if segs.last().map(String::as_str) == Some("OutcomeCmd") {
                writes.push(write);
            }
        }
    }
    assert_eq!(
        writes,
        ["reads"],
        "`outcome` 在登记处登了几回 · 写法：{writes:?}"
    );
}

#[test]
fn the_extractor_reads_a_registry_line() {
    let src = "x(\n    super::typed::asynchronous::<crate::control::bus::wire::BusSendCmd>(\n        \"发一封信\",\n    )\n    .keyed(\"id\"),\n super::typed::blocking::<crate::a::B>(\"读\").reads(),";
    let want: Vec<String> = ["crate", "control", "bus", "wire", "BusSendCmd"]
        .map(String::from)
        .to_vec();
    assert_eq!(keyed_handlers(src), vec![want]);
    // 带键那一行认不出类型：不认到上一行不带键的处理器头上（交一个空的，自检那一条红）。
    let src = "typed::blocking::<crate::a::B>(\"读\").reads(),\n other_spec(\"写\").keyed(\"id\"),";
    assert_eq!(keyed_handlers(src), vec![Vec::<String>::new()]);
}
