//! 登记处：一个功能一份文件、一个 `FEATURE`；`FEATURES` 一行一功能，有先后（`inbound_structure_guards` 两向钉住文件与这张表）。

// 各功能登记一行 typed 命令经它（测试档补形状那一层）。
use super::typed;

pub(super) mod accounts;
pub(super) mod assets;
pub(super) mod bus;
pub(super) mod files;
pub(super) mod machines;
pub(super) mod plan;
pub(super) mod screens;
pub(super) mod sessions;
pub(super) mod translate;

// 插件绑定（不是功能文件：私有的 `mod`，各扫描照这一形认；功能文件写 `pub(super) mod`）：独立进程那一种绑定怎么问一次。
mod link;
pub(crate) use link::manifest_of;
// 插件绑定：两种绑定进同一个登记处（运行时全集 · 独立进程的命令与 `start` 那一层翻译 · `gap` 的码）。
mod bind;
pub(crate) use bind::on_read_list;

// 假插件（插件流与两种绑定的判据共用）。
#[cfg(test)]
#[path = "../../../../../tests/backend/plugin/stream_fixture.rs"]
mod stream_fixture;

/// 编进来的功能，次序就是 [`commands_in`] 拼出来的次序。生成物（命令形状表 · 协议参考 · 形状指纹）与托管分岔只认它；
/// 运行时的（分派 · `hello` · `--commands` · 矩阵）认 [`all`]。
pub(crate) const FEATURES: &[crate::wire::spec::Feature] = &[
    sessions::FEATURE,
    accounts::FEATURE,
    files::FEATURE,
    machines::FEATURE,
    bus::FEATURE,
    screens::FEATURE,
    plan::FEATURE,
    assets::FEATURE,
    translate::FEATURE,
];

/// 常驻那一份 skill（入口 `ccm`）在仓里的那一份：只内嵌 `SKILL.md`（地图段照编进来的全部 `FEATURES` 现打）。
/// 同目录的 `<插件>.md` 是协议参考（界面专用的命令也在里面），不随 skill 装。装出去的那一份照开着的现打（[`resident_for`]）。
const RESIDENT: crate::wire::spec::Skill = crate::wire::spec::Skill {
    name: crate::wire::spec::RESIDENT_SKILL,
    dir: "src/shared/ccm",
    files: &[(
        "SKILL.md",
        include_bytes!("../../../../shared/ccm/SKILL.md"),
    )],
};

// ───────────────────────── 去处表：每条帧命令归哪份 agent skill ─────────────────────────

pub(crate) use crate::wire::spec::Audience;
use crate::wire::spec::AudienceRow;

/// 常驻那一份 skill 的命令（常驻那一份不归哪个功能，这一行住登记处）。
const RESIDENT_AUDIENCE: &[AudienceRow] = &[(
    Audience::Skill(crate::wire::spec::RESIDENT_SKILL),
    &["ping", "session-self", "outcome"],
)];

/// 常驻那一行在前，接着照 `FEATURES` 的先后各功能的 `audience`。
const AUDIENCE_PARTS: [&[AudienceRow]; FEATURES.len() + 1] = {
    let mut out: [&[AudienceRow]; FEATURES.len() + 1] = [RESIDENT_AUDIENCE; FEATURES.len() + 1];
    let mut i = 0;
    while i < FEATURES.len() {
        out[i + 1] = FEATURES[i].audience;
        i += 1;
    }
    out
};

/// 照 `FEATURES` 的先后各功能的 `cardless`。
#[cfg(test)]
const CARDLESS_PARTS: [&[(&str, &str)]; FEATURES.len()] = {
    let mut out: [&[(&str, &str)]; FEATURES.len()] = [&[]; FEATURES.len()];
    let mut i = 0;
    while i < FEATURES.len() {
        out[i] = FEATURES[i].cardless;
        i += 1;
    }
    out
};

/// 几份表一共几行。
const fn rows_in<T>(parts: &[&[T]]) -> usize {
    let (mut n, mut i) = (0, 0);
    while i < parts.len() {
        n += parts[i].len();
        i += 1;
    }
    n
}

/// 几份表照先后拼成一份（`fill` 只占位，`N` 恰是 [`rows_in`] 那个数时一格不剩）。
const fn flat<T: Copy, const N: usize>(parts: &[&[T]], fill: T) -> [T; N] {
    let mut out = [fill; N];
    let (mut k, mut i) = (0, 0);
    while i < parts.len() {
        let mut j = 0;
        while j < parts[i].len() {
            out[k] = parts[i][j];
            k += 1;
            j += 1;
        }
        i += 1;
    }
    assert!(k == N, "拼平的行数与 rows_in 对不上");
    out
}

/// 去处表：一行一个去处 ＋ 归它的命令名。各功能的那一份挂在它自己的 `FEATURE.audience` 上，这里只照 [`AUDIENCE_PARTS`] 拼平。
/// 编进来的每条帧命令在这里恰好一行，表里没有登记表外的名字（`skill_map_tests` 两向钉）；经插件绑定进来的命令不在表里。
pub(crate) const AUDIENCE: &[AudienceRow] =
    &flat::<_, { rows_in(&AUDIENCE_PARTS) }>(&AUDIENCE_PARTS, (Audience::NoSkill, &[]));

/// 不带命令卡片段的那几份（skill 名 · 为什么）：各功能的那一份挂在它自己的 `FEATURE.cardless` 上，这里只拼。只有判据读它（卡片段那一条）。
#[cfg(test)]
pub(crate) const CARDLESS: &[(&str, &str)] =
    &flat::<_, { rows_in(&CARDLESS_PARTS) }>(&CARDLESS_PARTS, ("", ""));

/// 这条帧命令的去处（表外的名字 ⇒ `None`）。
pub(crate) fn audience_of(cmd: &str) -> Option<Audience> {
    AUDIENCE
        .iter()
        .find(|(_, names)| names.contains(&cmd))
        .map(|(a, _)| *a)
}

/// 这条帧命令归不归某份 agent skill（`--commands` 的「agent 可用」照它筛）。
pub(crate) fn for_agent(cmd: &str) -> bool {
    matches!(audience_of(cmd), Some(Audience::Skill(_)))
}

/// 地图段的开头一行（前缀；括号里那半句写给读的人）。
pub(crate) const MAP_OPEN: &str = "<!-- 功能地图";
/// 地图段的收尾一行。
pub(crate) const MAP_CLOSE: &str = "<!-- /功能地图 -->";
/// 头一行里写给读的人的那半句。
const MAP_NOTE: &str =
    "生成物：由 `FEATURES` 生成，勿手改；重新生成见 `tests/backend/stream/skill_map_tests.rs`";

/// 地图段（含头尾两行）：照给的那几个插件的先后一插件一行（名字 · `summary` · 读哪份 skill）。
pub(crate) fn feature_map(list: &[crate::wire::spec::Feature]) -> String {
    let mut s = format!("{MAP_OPEN}（{MAP_NOTE}） -->\n");
    s.push_str("| 插件 | 适用场景 | 对应 skill |\n|---|---|---|\n");
    for f in list {
        let skills: Vec<String> = f.skills.iter().map(|k| format!("`{}`", k.name)).collect();
        let skills = if skills.is_empty() {
            "—".to_string()
        } else {
            skills.join(" · ")
        };
        s.push_str(&format!("| `{}` | {} | {} |\n", f.name, f.summary, skills));
    }
    s.push_str(MAP_CLOSE);
    s.push('\n');
    s
}

/// 换掉一份文本里的地图段，照给的那几个插件现打（段外一字不动）；没有完整的段 ⇒ `None`。
pub(crate) fn with_map(text: &str, list: &[crate::wire::spec::Feature]) -> Option<String> {
    let start = text.find(MAP_OPEN)?;
    let end = start + text[start..].find(MAP_CLOSE)? + MAP_CLOSE.len();
    let end = if text[end..].starts_with('\n') {
        end + 1
    } else {
        end
    };
    Some(format!(
        "{}{}{}",
        &text[..start],
        feature_map(list),
        &text[end..]
    ))
}

/// 常驻那一份照这几个开着的插件：`SKILL.md` 的地图段只列它们。
/// 不是编进来的（经绑定进来的插件）不进地图。造一次泄漏一份（进程里只照 `on()` 造一次）。
pub(crate) fn resident_for(on: &[crate::wire::spec::Feature]) -> &'static crate::wire::spec::Skill {
    let built: Vec<crate::wire::spec::Feature> = on
        .iter()
        .filter(|f| FEATURES.iter().any(|b| b.name == f.name))
        .copied()
        .collect();
    let files: Vec<(&'static str, &'static [u8])> = RESIDENT
        .files
        .iter()
        .map(|&(rel, bytes)| {
            let mapped = std::str::from_utf8(bytes)
                .ok()
                .and_then(|t| with_map(t, &built));
            match mapped {
                Some(t) => (rel, &*Box::leak(t.into_bytes().into_boxed_slice())),
                None => (rel, bytes),
            }
        })
        .collect();
    Box::leak(Box::new(crate::wire::spec::Skill {
        name: RESIDENT.name,
        dir: RESIDENT.dir,
        files: Box::leak(files.into_boxed_slice()),
    }))
}

/// 整套 skill：常驻那一份（照开着的现打）在前，接着开着的插件单开的，照 `FEATURES` 的先后（进程入口把它接给「装整套 ccm skill」那一处，
/// `control::machines::ccm_skill::on_skills`）。
pub(crate) fn skills() -> Vec<&'static crate::wire::spec::Skill> {
    static RESIDENT_ON: std::sync::OnceLock<&'static crate::wire::spec::Skill> =
        std::sync::OnceLock::new();
    let resident = *RESIDENT_ON.get_or_init(|| resident_for(on()));
    std::iter::once(resident).chain(skills_in(on())).collect()
}

/// 叫 `name` 的那一种「流」（常驻套接字上的第三档：`stream::flow` 照名字找），照开着的插件；没人登 ⇒ `None`。
pub(crate) fn flow(name: &str) -> Option<&'static crate::wire::spec::FlowSpec> {
    flow_in(on(), name)
}

// ───────────────────────── 开着的名单 ─────────────────────────

/// 这台开着的插件与起来时读那份文件的结局。只在本模块里可见：别处只拿 [`on`] 交出来的那一份清单拼，不问开没开。
struct Enabled {
    on: Vec<crate::wire::spec::Feature>,
    unreadable: Option<crate::common::said::Said>,
}

/// 读「这台关了哪几个」的那一手：那份文件的读写住 machines 的控制面，登记处不点名它，由进程入口经 [`on_read_off`] 接上。
type ReadOff = fn(&std::path::Path) -> crate::common::own_state::Read<Vec<String>>;

static READ_OFF: std::sync::OnceLock<ReadOff> = std::sync::OnceLock::new();

/// 进程入口接上读那份文件的那一手；接过一次 ⇒ `Err`。没接上（判据进程）⇒ 当没有那份文件，全开。
pub(crate) fn on_read_off(f: ReadOff) -> Result<(), ReadOff> {
    READ_OFF.set(f)
}

/// 此刻读一遍那份文件（没接上那一手 · 推不出家 ⇒ 当没有）。
fn read_off_now() -> crate::common::own_state::Read<Vec<String>> {
    match (READ_OFF.get(), crate::platform::paths::home_dir()) {
        (Some(f), Some(h)) => f(&h),
        _ => crate::common::own_state::Read::Absent,
    }
}

/// 文件里此刻关着的那几个（hello 与 `features-matrix` 的 `next` 照它）：没有那份 ⇒ 空；读不懂 ⇒ `None`。
fn next_off() -> Option<Vec<String>> {
    use crate::common::own_state::Read;
    match read_off_now() {
        Read::Present(off) => Some(off),
        Read::Absent => Some(Vec::new()),
        Read::Unreadable(_) => None,
    }
}

/// 照 `~/.cc-monitor/features.json` 读一次（没有 ⇒ 全开；读不懂 ⇒ 全开、记下那一句）。
fn read_enabled() -> Enabled {
    use crate::common::own_state::Read;
    let read = read_off_now();
    let (off, unreadable) = match read {
        Read::Present(off) => (off, None),
        Read::Unreadable(s) => (Vec::new(), Some(s)),
        Read::Absent => (Vec::new(), None),
    };
    Enabled {
        on: crate::wire::spec::enabled_from(all(), &off),
        unreadable,
    }
}

/// 进程起来后头一次用到时读一次（同一个进程只这一次）。
fn enabled() -> &'static Enabled {
    static E: std::sync::OnceLock<Enabled> = std::sync::OnceLock::new();
    E.get_or_init(read_enabled)
}

/// 运行时全集：编进来的在前，插件名单投的照名单先后（一个进程头一次用到时拼一回）。
pub(crate) fn all() -> &'static [crate::wire::spec::Feature] {
    bind::bound().all()
}

/// 这台开着的插件（照 [`all`] 的先后）。各汇总的生产入参。
pub(crate) fn on() -> &'static [crate::wire::spec::Feature] {
    &enabled().on
}

/// 起来时那份文件读不懂的那一句（读得懂 · 没有 ⇒ `None`）。
pub(crate) fn unreadable() -> Option<crate::common::said::Said> {
    enabled().unreadable.clone()
}

// ───────────────────────── 汇总：拿一份清单拼 ─────────────────────────

/// 这几个插件登的命令（照清单先后）。
pub(crate) fn commands_in(
    list: &[crate::wire::spec::Feature],
) -> impl Iterator<Item = &'static crate::wire::spec::CommandSpec> + '_ {
    list.iter().flat_map(|f| f.commands)
}

/// 这几个插件单开的 skill。
pub(crate) fn skills_in(
    list: &[crate::wire::spec::Feature],
) -> impl Iterator<Item = &'static crate::wire::spec::Skill> + '_ {
    list.iter().flat_map(|f| f.skills)
}

/// 这几个插件里叫 `name` 的那一种流。
pub(crate) fn flow_in(
    list: &[crate::wire::spec::Feature],
    name: &str,
) -> Option<&'static crate::wire::spec::FlowSpec> {
    list.iter().flat_map(|f| f.flows).find(|s| s.name == name)
}

/// 这几个插件登的一次性子命令。
pub(crate) fn oneshots_in(
    list: &[crate::wire::spec::Feature],
) -> impl Iterator<Item = &'static crate::wire::spec::OneshotRow> + '_ {
    list.iter().flat_map(|f| f.oneshots)
}

/// 这几个插件常驻起来时跑的（进程入口照开着的那一份跑）。
pub(crate) fn starts_in(
    list: &[crate::wire::spec::Feature],
) -> impl Iterator<Item = &'static crate::wire::spec::StartSpec> + '_ {
    list.iter().flat_map(|f| f.start)
}

/// 扩展点 `record_cells`：这几个插件给这一行附的格（照 `list` 的先后；没登 · 交 `None` 的不出）。
/// 进程入口照开着的那一份装进读记录那一口。
pub(crate) fn record_cells_in(
    list: &[crate::wire::spec::Feature],
    own: &crate::platform::Own,
    ask: &crate::wire::spec::CellAsk<'_>,
) -> Vec<cmd_wire::sessions::record::cells::RecordCell> {
    list.iter()
        .filter_map(|f| f.record_cells.and_then(|cells| cells(own, ask)))
        .collect()
}

/// 扩展点 `need_items`：照 `list` 的先后拼各插件填的这台计划里要人看的条目；没登的不出。
pub(crate) fn need_items_in(
    list: &[crate::wire::spec::Feature],
    tz: &crate::common::time::Tz,
) -> Vec<crate::wire::needs::NeedAt> {
    list.iter()
        .filter_map(|f| f.need_items)
        .flat_map(|items| items(tz))
        .collect()
}

/// 扩展点 `relay_tap`：这几个插件登的流上挂钩（照 `list` 的先后；没登的不出），带登它的插件名。
/// 进程入口照开着的那一份装进 `wire::relay_tap`。
pub(crate) fn relay_taps_in(
    list: &[crate::wire::spec::Feature],
) -> impl Iterator<Item = (&'static str, crate::wire::spec::RelayTapFn)> + '_ {
    list.iter().filter_map(|f| f.relay_tap.map(|t| (f.name, t)))
}

/// hello 的 `features`：`all` 里每个一格，不在 `on` 里 ⇒ `off`，托管那一形在这台起不来 ⇒ `gap`，否则 `on`；
/// `next` 不带（[`mark_next`] 照文件补）。
pub(crate) fn states_in(
    all: &[crate::wire::spec::Feature],
    on: &[crate::wire::spec::Feature],
    path: Option<&std::ffi::OsStr>,
) -> Vec<crate::wire::spec::FeatureState> {
    use crate::wire::spec::FeatureOn;
    all.iter()
        .map(|f| crate::wire::spec::FeatureState {
            name: f.name.to_string(),
            tier: f.tier,
            needs: f.needs.iter().map(|n| n.to_string()).collect(),
            state: if !on.iter().any(|g| g.name == f.name) {
                FeatureOn::Off
            } else if let Some(code) = f.gap(path) {
                FeatureOn::Gap {
                    code: code.to_string(),
                }
            } else {
                FeatureOn::On
            },
            next: None,
            title: f.title.map(|t| t()),
        })
        .collect()
}

/// 本机那一份 `FeatureState`（hello 与 `features-matrix` 本机那一列同用这一个取法）：照运行时全集，绑不上的插件那一格是 `gap`。
pub(crate) fn states() -> Vec<crate::wire::spec::FeatureState> {
    let path = crate::platform::shell::probe_path();
    let mut s = states_with(
        bind::bound(),
        on(),
        path.as_deref().map(std::ffi::OsStr::new),
    );
    mark_next(&mut s, next_off().as_deref());
    s
}

/// 每一格的 `next` 照文件里此刻关着的那几个（`off`）：不在里面 ⇒ 开着；`None`（那份读不懂）⇒ 不带。
pub(crate) fn mark_next(states: &mut [crate::wire::spec::FeatureState], off: Option<&[String]>) {
    for s in states {
        s.next = off.map(|off| !off.iter().any(|n| *n == s.name));
    }
}

/// 照一份拼好的全集与开着的那几个出那一列（[`states_in`]，绑不上的再改成 `gap`）。
fn states_with(
    b: &bind::Bound,
    on: &[crate::wire::spec::Feature],
    path: Option<&std::ffi::OsStr>,
) -> Vec<crate::wire::spec::FeatureState> {
    let mut s = states_in(b.all(), on, path);
    b.mark(&mut s);
    s
}

/// 常驻起来时跑开着的插件登的：进程内的照登记的先后逐个调 `start` 函数；独立进程写了 `start` 的另起一条线程各发一帧 `start`
/// （不挡常驻起来）。
pub(crate) fn start_all(own: &crate::platform::Own) {
    for s in starts_in(on()) {
        tracing::info!("[start] {}", s.name);
        (s.run)(own);
    }
    std::thread::spawn(|| bind::bound().start(on()));
}

// 判定与逐个关掉可选插件：要够得着 `Enabled` 与各汇总。
#[cfg(test)]
#[path = "../../../../../tests/backend/stream/feature_toggle_tests.rs"]
mod feature_toggle_tests;

// 每条命令都声明写法；条件写 · 带键点名的那一格真在入参里且必填。
#[cfg(test)]
#[path = "../../../../../tests/backend/wire/write_kind_tests.rs"]
mod write_kind_tests;
