//! 公历换算（Howard Hinnant 的 `days_from_civil` / `civil_from_days`，前推公历、负年按 `div_euclid`）与 Claude 记录里的 ISO8601 时刻。
//! 后端各处要「天数 ⇄ 年月日」、解一个 `YYYY-MM-DDTHH:MM:SS(.fff)?Z`、或把一个时刻写成给人看的样子（[`fmt_at`]）都调这里。
//! 给人看的时刻一律按**看的那一台**的时区（[`Tz`]，请求带来的），不按这台后端自己的钟。

/// 公历 (年, 月, 日) ⇒ 自 1970-01-01 起第几天。
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let (m, d) = (i64::from(m), i64::from(d));
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// 自 1970-01-01 起第几天 ⇒ 公历 (年, 月, 日)。换算只住 `copy_core::civil_from_days` 一份。
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let (y, m, d) = copy_core::civil_from_days(z);
    // 月 ∈ 1..=12、日 ∈ 1..=31，转窄不丢。
    (y, m as u32, d as u32)
}

/// `YYYY-MM-DDTHH:MM:SS(.f{1,})?Z` ⇒ 自 1970 起的毫秒（UTC）。小数秒取前 3 位、不足右补 0；太短或某格不是数字 ⇒ `None`。
pub fn parse_iso8601_ms(s: &str) -> Option<i64> {
    if s.len() < 19 {
        return None;
    }
    let num = |r: std::ops::Range<usize>| -> Option<i64> {
        let t = s.get(r)?;
        t.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| t.parse().ok())?
    };
    let (year, mon, day) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (hour, min, sec) = (num(11..13)?, num(14..16)?, num(17..19)?);
    let millis = if s.as_bytes().get(19) == Some(&b'.') {
        let frac: String = s[20..]
            .chars()
            .take_while(char::is_ascii_digit)
            .take(3)
            .collect();
        format!("{frac:0<3}").parse::<i64>().unwrap_or(0)
    } else {
        0
    };
    let days = days_from_civil(year, u32::try_from(mon).ok()?, u32::try_from(day).ok()?);
    Some((days * 86_400 + hour * 3_600 + min * 60 + sec) * 1_000 + millis)
}

const DAY: i64 = 86_400;

/// **看的那一台的时区**（请求信封 `tz` · CLI `--tz` · 流开头的 `--tz`，值是 IANA 名，如 `Asia/Shanghai`）。
/// 写「几点」「今天 / 昨天」的那几处都按它排，不按这台后端自己的钟：远端回的时刻字是给看的人看的。
/// 偏移按**那一刻**算（夏令时跟着那一刻）；时区库随二进制带（jiff 的 `tzdb-bundle-always`），各平台同一份。
/// 没带 · 不是字符串 · 库里没有这个名 ⇒ 按 UTC 算（[`Tz::default`]，协议里写明），但不冒充成「看的那一台在 UTC」（[`Tz::viewer_zone`] 说不出）。
/// 另认一个词 [`TZ_HERE`]：看的人就在答话这一台上 ⇒ 按这台系统的钟（夏令时同样按那一刻）。命令行那一形（一次性命令 · 流模式起参）
/// **没写** `--tz` 就是它（[`Tz::here`]）：argv 只有这台上的进程起得了，从别台起的都显式交 `--tz`。
#[derive(Clone, Debug)]
pub struct Tz(Zone);

#[derive(Clone, Debug)]
enum Zone {
    Named(jiff::tz::TimeZone),
    Here,
    /// 没说（没带 · 不是字符串 · 库里没有这个名）：按 UTC 算，但说不出看的那一台是哪个时区（不冒充成 `UTC`）。
    Unsaid,
}

/// 「看的人就在这台上」那个词（`--tz local`）。
pub const TZ_HERE: &str = "local";

/// 这一台说得出的时区名：`TZ` · `/etc/localtime` 那条链 · 系统答的名里第一个时区库认得的（`platform::tz::iana_name` 每一步都问 [`Tz::iana`]）；都不认 ⇒ `None`。
fn here_name() -> Option<String> {
    crate::platform::tz::iana_name(|n| Tz::iana(n).is_some())
}

/// 同一个时区 ⇔ 同一个 IANA 名（UTC 与 UTC 相等）；「这一台」只等于「这一台」。
impl PartialEq for Tz {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Zone::Named(a), Zone::Named(b)) => a.iana_name() == b.iana_name(),
            (Zone::Here, Zone::Here) | (Zone::Unsaid, Zone::Unsaid) => true,
            _ => false,
        }
    }
}

/// 没说的那一种（[`Zone::Unsaid`]）：按 UTC 算。
impl Default for Tz {
    fn default() -> Self {
        Self(Zone::Unsaid)
    }
}

impl Tz {
    /// 按 IANA 名找（或 [`TZ_HERE`]）；找不到 ⇒ `None`（调用方按认不得 ⇒ UTC）。
    pub fn named(name: &str) -> Option<Self> {
        if name == TZ_HERE {
            return Some(Self(Zone::Here));
        }
        jiff::tz::TimeZone::get(name)
            .ok()
            .map(|z| Self(Zone::Named(z)))
    }

    /// 只认 IANA 名（不认 [`TZ_HERE`]）：存进盘的时区（轮换规则的 `tz`）按它读，判出来的不随后端那台变。
    pub fn iana(name: &str) -> Option<Self> {
        jiff::tz::TimeZone::get(name)
            .ok()
            .map(|z| Self(Zone::Named(z)))
    }

    /// 「看的人就在这一台」（[`TZ_HERE`]）：命令行那一形没写 `--tz` 时就是它。
    pub fn here() -> Self {
        Self(Zone::Here)
    }

    /// 转得给别台的那个名（`--tz` · 信封 `tz`），恒说得出：说了名 ⇒ 那个名（UTC ⇒ `UTC`）；没说 ⇒ 照算的那一个 `UTC` 明说；
    /// 「这一台」⇒ 这台说得出的时区名（`TZ` · 那条链 · 系统答的里第一个时区库认得的），都说不出 ⇒ `UTC`。不交 ⇒ 那台按它自己的钟写，就错到那台去了。
    pub fn iana_name(&self) -> String {
        match &self.0 {
            Zone::Named(z) => z.iana_name().unwrap_or("UTC").to_string(),
            Zone::Here => here_name().unwrap_or_else(|| "UTC".to_string()),
            Zone::Unsaid => "UTC".to_string(),
        }
    }

    /// 看的那一台**说得出**的自己的时区名（「设成看的那一台的时区」那一类按钮用）：说了名 ⇒ 那个名；
    /// 「这一台」⇒ 这台系统的时区名（说不出 ⇒ `None`）；没说 ⇒ `None`（照实说不出，不冒充成 `UTC`）。
    pub fn viewer_zone(&self) -> Option<String> {
        match &self.0 {
            Zone::Named(_) => Some(self.iana_name()),
            Zone::Here => here_name(),
            Zone::Unsaid => None,
        }
    }

    /// 信封那一格的读法（帧面 `tz` · CLI `--tz` · 流开头 `--tz` 同一处读）：带了且认得 ⇒ 那个时区，别的（没带 · 不是串 · 认不得）⇒ UTC。
    pub fn of(v: Option<&str>) -> Self {
        v.and_then(Self::named).unwrap_or_default()
    }

    /// 时刻 `t`（unix 秒）那一刻比 UTC 快几秒。
    pub fn offset_secs(&self, t: i64) -> i64 {
        match &self.0 {
            Zone::Named(z) => {
                jiff::Timestamp::from_second(t).map_or(0, |ts| i64::from(z.to_offset(ts).seconds()))
            }
            Zone::Here => crate::platform::tz::offset_secs(t).unwrap_or(0),
            Zone::Unsaid => 0,
        }
    }

    /// 时刻 `t`（unix 秒）在这个时区的钟上是第几秒（[`hm`] · [`section_text`] 那几格的入参）。
    pub fn local(&self, t: i64) -> i64 {
        t + self.offset_secs(t)
    }
}

/// **复制详情里那一行时刻的空位**：详情在答话那台深处拼好（那一层不知道看的人是谁），时刻先写成这个空位，
/// 出去那一下（流的写者 · CLI 的出口）按看的那一台的时区填成 `YYYY-MM-DD HH:MM:SS ±HH:MM`（[`fill_at`]）。
/// 漏填一处 ⇒ 看的人看得见这个空位，不会悄悄按哪台的钟写错。
const AT_OPEN: &str = "⟦at:";
const AT_CLOSE: char = '⟧';

/// 时刻 `t`（unix 秒）的空位。
pub fn at_slot(t: i64) -> String {
    format!("{AT_OPEN}{t}{AT_CLOSE}")
}

/// 把一段字里的时刻空位（[`at_slot`]）按看的那一台的时区填好（带偏移，`copy_core::detail::stamp`）；没有空位 ⇒ 原样。
/// 填进去的只有数字 · `-` · `:` · `+` · 空格，放进 JSON 串里不用转义（流的写者对整行调它）。
pub fn fill_at<'a>(s: &'a str, tz: &Tz) -> std::borrow::Cow<'a, str> {
    if !s.contains(AT_OPEN) {
        return std::borrow::Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find(AT_OPEN) {
        out.push_str(&rest[..i]);
        let after = &rest[i + AT_OPEN.len()..];
        match after
            .find(AT_CLOSE)
            .and_then(|j| Some((j, after[..j].parse::<i64>().ok()?)))
        {
            Some((j, t)) => {
                out.push_str(&copy_core::detail::stamp(t, tz.offset_secs(t)));
                rest = &after[j + AT_CLOSE.len_utf8()..];
            }
            None => {
                out.push_str(AT_OPEN);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    std::borrow::Cow::Owned(out)
}

/// 一个时刻（unix 秒）按此刻与看的那一台的时区写给人看：当天 `HH:MM` · 当年 `MM-DD HH:MM` · 别的年 `YYYY-MM-DD HH:MM`。
/// 界面与终端要显示的时刻都由后端经它写好再交出去（界面零换算）。
pub fn fmt_at(t: i64, now: i64, tz: &Tz) -> String {
    let local = tz.local(t);
    let day = local.div_euclid(DAY);
    let today = tz.local(now).div_euclid(DAY);
    let hm = hm(local);
    if day == today {
        return hm;
    }
    let (y, m, d) = civil_from_days(day);
    if y == civil_from_days(today).0 {
        format!("{m:02}-{d:02} {hm}")
    } else {
        format!("{y}-{m:02}-{d:02} {hm}")
    }
}

/// 距今（只写未来）：`+12m` · `+1h50m` · `+2h` · `+3d`（满 24h 只写天）；已过 ⇒ `None`。分钟向上取整。
/// 写法只住 `copy_core::rel_duration` 一处（短时长那一套，同一份金样）。
pub(crate) fn fmt_rel(t: i64, now: i64) -> Option<String> {
    copy_core::rel_duration(t.saturating_sub(now).saturating_mul(1_000))
}

/// 成品写时刻字的那一把钟：此刻 ＋ 看的那一台的时区（[`Tz`]：应答按请求信封的 `tz`，推送帧按连接的 `tz`，缺了按 UTC）。
/// 有类型的成品逐格按它写 `…Text` / `…RelText`（同 [`with_texts`] 一个写法）。
#[derive(Debug, Clone, PartialEq)]
pub struct TextClock {
    pub now: i64,
    pub(crate) tz: Tz,
}

impl TextClock {
    /// 此刻 `now`（unix 秒）按看的那一台的时区。
    pub fn new(now: u64, tz: &Tz) -> Self {
        TextClock {
            now: i64::try_from(now).unwrap_or(i64::MAX),
            tz: tz.clone(),
        }
    }

    /// 那一刻写给人看的样子（[`fmt_at`]）。
    pub fn text(&self, t: u64) -> crate::common::cells::Words {
        crate::common::cells::Words(fmt_at(
            i64::try_from(t).unwrap_or(i64::MAX),
            self.now,
            &self.tz,
        ))
    }

    /// 那一刻距今（[`fmt_rel`]；已过 ⇒ `None`）。
    pub fn rel(&self, t: u64) -> Option<crate::common::cells::Words> {
        fmt_rel(i64::try_from(t).unwrap_or(i64::MAX), self.now).map(crate::common::cells::Words)
    }

    /// 那一刻落在看的那一台日历上的哪天，比今天晚几天（本地日期直接比：明天 ⇒ 1，今天 ⇒ 0，昨天 ⇒ -1）。
    pub fn days_from_today(&self, t: u64) -> i64 {
        let t = i64::try_from(t).unwrap_or(i64::MAX);
        self.tz.local(t).div_euclid(DAY) - self.tz.local(self.now).div_euclid(DAY)
    }

    /// 那一刻的钟面 `HH:MM`（看的那一台的时区，不写日子）。
    pub fn face(&self, t: u64) -> crate::common::cells::Words {
        crate::common::cells::Words(hm(self.tz.local(i64::try_from(t).unwrap_or(i64::MAX))))
    }
}

/// ★ 一段时长（分钟）写成窗口键（唯一写法，机器键；给人看的名字经文案表写，`faces/accounts/quota/quota_rows.rs` 的 `window_label`）：
/// 整天 ⇒ `7d` · 整点 ⇒ `5h` · 否则 ⇒ `90m`；不是正数 ⇒ 缺。各家照窗口时长认不出语义位时，键照它写。
pub fn span_key(minutes: i64) -> Option<String> {
    if minutes <= 0 {
        return None;
    }
    SPAN_UNITS
        .iter()
        .find(|(_, n)| minutes % n == 0)
        .map(|(u, n)| format!("{}{u}", minutes / n))
}

/// 窗口键的单位与每单位几分钟（[`span_key`] · [`key_secs`] 两个方向同出这一张；大的在前，照先后取头一个整除的）。
const SPAN_UNITS: [(&str, i64); 3] = [("d", 24 * 60), ("h", 60), ("m", 1)];

/// ★ 窗口键 ⇒ 窗长（秒）（[`span_key`] 的反方向）：`5h` ⇒ 18000 · `7d` ⇒ 604800 · `30d` ⇒ 2592000；
/// 带分档的键（`7d:opus`）照冒号前那一段；认不出 ⇒ 缺。
pub fn key_secs(key: &str) -> Option<u64> {
    let head = key.split(':').next()?;
    SPAN_UNITS.iter().find_map(|(u, n)| {
        let k = head
            .strip_suffix(u)?
            .parse::<u64>()
            .ok()
            .filter(|k| *k > 0)?;
        Some(k * u64::try_from(*n).ok()? * 60)
    })
}

/// 本地钟秒数 ⇒ 钟面 `HH:MM`（不写日子）。
pub fn hm(local: i64) -> String {
    let secs = local.rem_euclid(DAY);
    format!("{:02}:{:02}", secs / 3600, (secs % 3600) / 60)
}

/// 本地钟秒数 ⇒ 钟面 `HH:MM:SS`（终端快照那一格）。
pub(crate) fn hms(local: i64) -> String {
    let secs = local.rem_euclid(DAY);
    format!(
        "{:02}:{:02}:{:02}",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    )
}

/// 秒时刻 ⇒ 看的那一台钟上的 `HH:MM:SS`。
pub fn secs_hms(t: i64, tz: &Tz) -> String {
    hms(tz.local(t))
}

/// 记录里写着的 ISO 时刻 ⇒ 看的那一台钟上的 `HH:MM`（记录卡 · 轮次起止 · 分叉那一轮）。解不出 ⇒ `None`。
pub fn iso_hm(iso: &str, tz: &Tz) -> Option<String> {
    parse_iso8601_ms(iso).map(|ms| ms_hm(ms, tz))
}

/// 毫秒时刻 ⇒ 看的那一台钟上的 `HH:MM`（子运行开始 · 终端快照那几处）。
pub fn ms_hm(ms: i64, tz: &Tz) -> String {
    hm(tz.local(ms.div_euclid(1_000)))
}

/// **此刻**：后端各处取当前墙钟只走这一个（`clippy.toml` 的 `disallowed-methods`：别处直接问系统钟 clippy 红）。
/// 正式构建里它就是系统钟；只有带特性 `shots` 编的后端（截图台架）认台架交来的起点时刻、从那一刻接着走（[`shots_clock`]）。
#[expect(
    clippy::disallowed_methods,
    reason = "后端取墙钟的唯一那一处：别处一律经它"
)]
pub fn now() -> std::time::SystemTime {
    #[cfg(feature = "shots")]
    if let Some(t) = shots_clock::now() {
        return t;
    }
    std::time::SystemTime::now()
}

/// 截图台架的拨钟：起点时刻由台架交（环境变量 `CCM_SHOTS_NOW_MS`，unix 毫秒）；进程头一回问钟那一刻对上它，之后照系统钟接着走
/// （记的是两者之差，不另起一只钟）。没给 · 解不出 ⇒ 不拨（`None`，照系统钟）。默认构建里这一段不编进去。
#[cfg(feature = "shots")]
mod shots_clock {
    use std::sync::OnceLock;
    use std::time::{Duration, SystemTime};

    /// （往后拨?, 拨多少）。
    static SHIFT: OnceLock<Option<(bool, Duration)>> = OnceLock::new();

    #[expect(
        clippy::disallowed_methods,
        reason = "截图台架的拨钟以系统钟为底，只在带特性 `shots` 的构建里编"
    )]
    pub(super) fn now() -> Option<SystemTime> {
        let sys = SystemTime::now();
        let (ahead, d) = (*SHIFT.get_or_init(|| {
            let ms: u64 = std::env::var("CCM_SHOTS_NOW_MS")
                .ok()?
                .trim()
                .parse()
                .ok()?;
            let at = SystemTime::UNIX_EPOCH + Duration::from_millis(ms);
            Some(match at.duration_since(sys) {
                Ok(d) => (true, d),
                Err(e) => (false, e.duration()),
            })
        }))?;
        if ahead {
            sys.checked_add(d)
        } else {
            sys.checked_sub(d)
        }
    }
}

/// 此刻（unix 毫秒）：「此刻」的两个读口之一（另一个是 [`now_secs`]），别处不另写换算（`one_clock_guard` C6）。
/// 早于纪元 ⇒ `0`；放不进 `u64` ⇒ `u64::MAX`。要 `i64` 的读者在调用处写 `as i64`（`u64` 毫秒到 2.9 亿年都放得进 `i64`）。
pub fn now_ms() -> u64 {
    now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// 此刻（unix 秒，向下取整）。
pub fn now_secs() -> u64 {
    now_ms() / 1_000
}

/// 文件的修改时间（本地钟秒数；`today` ＝ 本地今天是第几天）⇒ `(列里那一格, 完整那一格)`：
/// 今天 `15:01` · 今年 `10-02` · 往年 `2025-12-31`；完整 `2026-10-02 15:01:23`。
pub(crate) fn mtime_texts(local: i64, today: i64) -> (String, String) {
    let day = local.div_euclid(DAY);
    let (y, m, d) = civil_from_days(day);
    let short = if day == today {
        hm(local)
    } else if y == civil_from_days(today).0 {
        format!("{m:02}-{d:02}")
    } else {
        format!("{y:04}-{m:02}-{d:02}")
    };
    (short, format!("{y:04}-{m:02}-{d:02} {}", hms(local)))
}

/// [`mtime_texts`] 按此刻与看的那一台的时区（`files-ls` · `files-stat` 回包那一下）。
pub fn mtime_texts_now(secs: u64, tz: &Tz) -> (String, String) {
    let today = tz.local(now_secs() as i64).div_euclid(DAY);
    mtime_texts(tz.local(i64::try_from(secs).unwrap_or(i64::MAX)), today)
}

// ───────── 历史页那几格（入参都是本地钟秒数：调用方先按各自那一刻的偏移排过）─────────

/// 本地钟秒数那一天的 `MM-DD`。
fn md(local: i64) -> String {
    let (_, m, d) = civil_from_days(local.div_euclid(DAY));
    format!("{m:02}-{d:02}")
}

/// 分段头：今天 · 昨天 · 本周（周一起，周日算上一周的末尾）· 再往前按月（今年 `9 月`、往年 `2025 年 9 月`）。
pub(crate) fn section_text(at: i64, now: i64) -> String {
    let (day, today) = (at.div_euclid(DAY), now.div_euclid(DAY));
    if day >= today {
        return copy_core::copy_text("history.section.today", &[]);
    }
    if day == today - 1 {
        return copy_core::copy_text("history.section.yesterday", &[]);
    }
    // 1970-01-01 是周四 ⇒ 以周一为 0 时它是 3。
    let dow = (today + 3).rem_euclid(7);
    if day >= today - dow {
        return copy_core::copy_text("history.section.week", &[]);
    }
    let (y, m, _) = civil_from_days(day);
    let month = m.to_string();
    if y == civil_from_days(today).0 {
        copy_core::copy_text("history.section.month", &[("month", &month)])
    } else {
        copy_core::copy_text(
            "history.section.yearMonth",
            &[("year", &y.to_string()), ("month", &month)],
        )
    }
}

/// 行尾那一格：今天 `14:02` · 昨天 `10-01 22:10` · 更早 `09-30`（不是今年的 `2025-09-30`）。
pub(crate) fn row_time(at: i64, now: i64) -> String {
    let (day, today) = (at.div_euclid(DAY), now.div_euclid(DAY));
    if day >= today {
        return hm(at);
    }
    if day == today - 1 {
        return format!("{} {}", md(at), hm(at));
    }
    let y = civil_from_days(day).0;
    if y == civil_from_days(today).0 {
        md(at)
    } else {
        format!("{y}-{}", md(at))
    }
}

/// 内容头那一段：`09-30 03:00 – 10-01 04:57`；同一天 `02:01–14:02`（今天）或 `09-30 02:01–14:02`。
pub(crate) fn span_text(from: i64, to: i64, now: i64) -> String {
    let (a, b) = (from.div_euclid(DAY), to.div_euclid(DAY));
    if a == b {
        return if b == now.div_euclid(DAY) {
            format!("{}–{}", hm(from), hm(to))
        } else {
            format!("{} {}–{}", md(from), hm(from), hm(to))
        };
    }
    format!("{} {} – {} {}", md(from), hm(from), md(to), hm(to))
}

/// 会话内查找那一行的时刻：今天 `01:52` · 昨天 `昨天 18:20` · 更早 `09-30 18:20`（不是今年的 `2025-09-30 18:20`）。
pub(crate) fn hit_time(at: i64, now: i64) -> String {
    let (day, today) = (at.div_euclid(DAY), now.div_euclid(DAY));
    if day >= today {
        return hm(at);
    }
    if day == today - 1 {
        return format!(
            "{} {}",
            copy_core::copy_text("history.section.yesterday", &[]),
            hm(at)
        );
    }
    let y = civil_from_days(day).0;
    if y == civil_from_days(today).0 {
        format!("{} {}", md(at), hm(at))
    } else {
        format!("{y}-{} {}", md(at), hm(at))
    }
}

/// 会话内查找命中的时刻按此刻与看的那一台的时区写（[`hit_time`]）；读不出（`0`）⇒ 空串。
pub fn hit_text(ts_ms: i64, tz: &Tz) -> String {
    if ts_ms <= 0 {
        return String::new();
    }
    hit_time(
        tz.local(ts_ms.div_euclid(1_000)),
        tz.local(now_secs() as i64),
    )
}

/// 历史页行尾那一格（一行的 `at` · 一组的最近活动同一个写法）：毫秒，按看的那一台的时区。
pub fn history_at_text(at: i64, now_ms: i64, tz: &Tz) -> crate::common::cells::Words {
    let l = |ms: i64| tz.local(ms.div_euclid(1_000));
    crate::common::cells::Words(row_time(l(at), l(now_ms)))
}

/// **历史页一行的三格**：`at` ⇒ 行尾那一格 ＋ 分段头；`from` → `to` ⇒ 内容头那一段。
/// 时刻是毫秒；按看的那一台的时区排（偏移按各自那一刻）。
pub fn history_times(
    at: i64,
    from: i64,
    to: i64,
    now_ms: i64,
    tz: &Tz,
) -> (
    crate::common::cells::Words,
    crate::common::cells::Words,
    crate::common::cells::Words,
) {
    let l = |ms: i64| tz.local(ms.div_euclid(1_000));
    let now = l(now_ms);
    (
        history_at_text(at, now_ms, tz),
        crate::common::cells::Words(section_text(l(at), now)),
        crate::common::cells::Words(span_text(l(from), l(to), now)),
    )
}

#[cfg(test)]
#[path = "../../../tests/backend/common/time_tests.rs"]
mod tests;
