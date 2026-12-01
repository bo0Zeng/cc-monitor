//! 接常驻流那一段握手（`ccm -- --resident-attach`，`IPC-PROTOCOL.md` 载体表「常驻套接字」）：
//! 链路一开就写 attach 行（不等 hello：hello 写在分档之前），再读小中继的拒绝行或 hello、读回话（带那台相对这一版的新旧）——
//! 从开出链路到通着一个来回。桌面与手机同一份零件；两端都整段走 [`handshake`]（经 [`crate::feed`]）。

use crate::client::{split_and_park, BackendHello, ParkedWriter};
use crate::line::Downstream;
use cap_core::{Cap, Over};
use cmd_wire::attach::{AttachLine, AttachReply, Relation, Yes, REFUSE_MALFORMED};
use cmd_wire::sessions::record::watch::WatchAsk;
use comms_inward::line::{read_capped_line, CappedLine};
use copy_core::copy_text;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt, BufReader, ReadHalf, WriteHalf};

/// 握手那两行（hello · attach 回话）的上限：hello 实测 8.6 KB（10-13：命令名 · 撤不动名单 · 每条 typed 命令的形状指纹三张表，
/// typed 命令越多越长），64 KiB 给足余量，又堵死「一直发字节不发换行」。
/// 超了：拒收＋回错（握手当场失败，原因带上那一行多长）。
pub const HANDSHAKE_LINE_CAP: Cap = Cap {
    bytes: 64 * 1024,
    over: Over::Reject,
};

/// 小中继断开时第一行就是它（`{"attach":"refused","reason":…}`）⇒ 那个原因；不是 ⇒ `None`。
pub fn relay_refusal(first: &str) -> Option<String> {
    match AttachReply::of(first)? {
        AttachReply::Refused { reason } => Some(reason),
        AttachReply::Ok { .. } => None,
    }
}

/// attach 行：「我要流」＋ 看的这一台的时区 ＋ 手上这一版的身份 ＋ 在看名单（本机那一条：同机不压）。
/// `tz` ⇒ `None` 不带（后端按 UTC 写推来的钟面）；`mine` ⇒ `None` 不带（那台就不回新旧）；`watch` 照名单台此刻那份（[`crate::watch::Desk::ask_for_attach`]）。
pub fn attach_line(tz: Option<&str>, mine: Option<&str>, watch: Option<WatchAsk>) -> String {
    line_of(tz, mine, watch, false, false)
}

/// 桌面壳连本机后端那一行：同 [`attach_line`]，另要那台折好的成品（`folded`：会话整条 · 活卡那一处，壳不折）。
pub fn folded_attach_line(tz: Option<&str>, watch: WatchAsk) -> String {
    line_of(tz, None, Some(watch), false, true)
}

/// 只问新旧那一行（桌面壳探本机口问口上那一份别的构建）：手上这一版 ＋ `probe`，别的格不带；那台回完回话就关（回话由 [`probe_relation`] 读）。
pub fn probe_line(mine: &str) -> String {
    AttachLine {
        mine: Some(mine.to_string()),
        probe: true,
        ..AttachLine::default()
    }
    .line()
}

/// 要流的 attach 行只在这一处拼（本机 · 远端 · 手机；名单只拼 `sids`）；`deflate` ⇒ 要那台把回话之后的字节整条压过来；`folded` ⇒ 要折好的成品。
fn line_of(
    tz: Option<&str>,
    mine: Option<&str>,
    watch: Option<WatchAsk>,
    deflate: bool,
    folded: bool,
) -> String {
    AttachLine {
        attach: Yes,
        tz: tz.map(str::to_string),
        mine: mine.map(str::to_string),
        deflate,
        // attach 行只带在看的会话 id；主线外清单 · 留着的接上之后经 `stream-watch` 报（`watch::Desk::up`）。
        watch: watch.map(|w| w.sids),
        folded,
        probe: false,
        // 经没经小中继由小中继置，客户端不报。
        via_attach: false,
    }
    .line()
}

/// attach 回话：「可以」⇒ 那台相对 `mine` 的新旧（没回 ⇒ 不可比）＋ 认没认 deflate；拒了 ⇒ [`AttachFail::Refused`]（原因原样）；别的 ⇒ 那一句。
pub fn attach_reply(line: &str) -> Result<(Relation, bool), AttachFail> {
    match AttachReply::of(line) {
        Some(AttachReply::Ok { relation, deflate }) => {
            Ok((relation.unwrap_or(Relation::Incomparable), deflate))
        }
        Some(AttachReply::Refused { reason }) => Err(AttachFail::Refused(reason)),
        None => Err(AttachFail::Reply(copy_text(
            "rsRemoteResident.handshake.refused",
            &[(
                "why",
                &copy_text("rsRemoteResident.handshake.notAttachReply", &[]),
            )],
        ))),
    }
}

/// 同 [`attach_reply`]，另认「那台认不得这一形 attach 行」（拒成 [`REFUSE_MALFORMED`]）⇒ 那台比这一形早 ⇒ [`AttachFail::Old`]。
/// 「拒成 malformed 就当旧」只在这里判：握手（[`handshake`]）与只问新旧（[`probe_relation`]）都经它。
pub fn reply_or_old(line: &str) -> Result<(Relation, bool), AttachFail> {
    match attach_reply(line) {
        Err(AttachFail::Refused(r)) if r == REFUSE_MALFORMED => Err(AttachFail::Old),
        r => r,
    }
}

/// 只问新旧那一问的回话 ⇒ 那台相对手上这一版的新旧：回话里那一格（没带 ⇒ 不可比）· 旧（[`reply_or_old`]）· 拒成别的 · 不是回话 ⇒ 不可比。
pub fn probe_relation(line: &str) -> Relation {
    match reply_or_old(line) {
        Ok((relation, _)) => relation,
        Err(AttachFail::Old) => Relation::Older,
        Err(_) => Relation::Incomparable,
    }
}

/// 一行 hello：自报的身份 ＋ 全形（解不开 ⇒ 只有头）。
#[derive(Debug, Clone)]
pub struct Hello {
    pub build_id: String,
    /// 那一行原样（宿主要读别的几格时照它的帧类型再解一遍）。
    pub line: String,
    /// 全形解得开 ⇒ 那一帧；解不开 ⇒ `None`（认得出是我们的后端、哪一版，别的一格都不信：一条命令不发、一帧不进）。
    pub frame: Option<cmd_wire::frame::Hello>,
}

impl Hello {
    /// 两步：先只解头（不是 hello / 头解不出 ⇒ `None`：那头不是我们的后端），再解全形。
    pub fn parse(line: &str) -> Option<Hello> {
        let line = line.trim();
        let head = cmd_wire::frame::HelloHead::of(line)?;
        let frame = match cmd_wire::frame::decode::<serde::de::IgnoredAny>(line) {
            Ok(cmd_wire::frame::Frame::Hello(h)) => Some(h),
            _ => None,
        };
        Some(Hello {
            build_id: head.build_id,
            line: line.to_string(),
            frame,
        })
    }

    /// 见证：全形解不开 ⇒ 按只有头的那一帧给（能力事实全空、帧种全对不上）。
    pub fn witness(&self) -> BackendHello {
        match &self.frame {
            Some(h) => BackendHello::of(h),
            None => BackendHello::of(&cmd_wire::frame::Hello {
                build_id: self.build_id.clone(),
                ..Default::default()
            }),
        }
    }
}

/// 握手走不通在哪一步。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttachFail {
    /// 小中继拒了（`absent` 没人在听 · `unreachable` 别的原因），原因原样。
    Refused(String),
    /// 那台认不得这一形 attach 行（回 `malformed-attach`）：比这一形早 ⇒ 当旧。
    Old,
    /// 第一行不是 hello：那头不是 cc-monitor 后端（原样带回）。
    NotOurs(String),
    /// 没说完就断了 / 读不动 / 超过期限（`hello` = 断在等 hello 那一步）；带那一句与原话。
    Cut {
        hello: bool,
        said: String,
        raw: String,
    },
    /// attach 回话不是「可以」：那一句。
    Reply(String),
}

/// 握完手的那一条：读半边（带缓冲，紧跟 attach 的帧已在里面；那台认了 deflate ⇒ 边读边解）· 停着的写半边 · hello · 那台相对这一版 · attach 行带过的名单。
pub struct Attached<S> {
    pub reader: Downstream<ReadHalf<S>>,
    pub writer: ParkedWriter<WriteHalf<S>>,
    pub hello: Hello,
    pub relation: Relation,
    /// attach 行交过去的名单（只有 `sids`；没交 ⇒ `None`）：接上之后交 `watch::Desk::up`。
    pub carried: Option<WatchAsk>,
}

async fn line_within<R>(r: &mut R, hello: bool, within: Duration) -> Result<String, AttachFail>
where
    R: tokio::io::AsyncBufRead + Unpin,
{
    let mut buf = Vec::new();
    match tokio::time::timeout(within, read_capped_line(r, &mut buf, HANDSHAKE_LINE_CAP)).await {
        Err(_) => Err(cut_short(hello, format!("{} ms", within.as_millis()))),
        Ok(Ok(CappedLine::Line)) => Ok(String::from_utf8_lossy(&buf)
            .trim_end_matches(['\n', '\r'])
            .to_string()),
        Ok(Ok(CappedLine::TooLong(n))) => Err(cut_short(hello, format!("line of {n} bytes"))),
        Ok(Ok(CappedLine::Eof)) => Err(cut_short(hello, String::new())),
        Ok(Err(e)) => Err(read_failed(hello, e.to_string())),
    }
}

/// 握手那一行没说完（等 hello · 等 attach 回话）。
fn cut_short(hello: bool, raw: String) -> AttachFail {
    let said = copy_text("reason.link.lost", &[]);
    AttachFail::Cut { hello, said, raw }
}

/// 握手那一行读不动。
fn read_failed(hello: bool, raw: String) -> AttachFail {
    AttachFail::Cut {
        hello,
        said: copy_text("rsRemoteResident.handshake.readFailed", &[]),
        raw,
    }
}

/// 整段握手：写 attach 行（`mine` ＝ 手上这一版；没带 ⇒ 新旧记不可比；`watch` ＝ 在看名单；`deflate` ⇒ 要那台压）→ 读第一行（拒绝 ⇒ [`AttachFail::Refused`]；不是 hello ⇒
/// [`AttachFail::NotOurs`]）→ 读回话（认不得这一形 ⇒ [`AttachFail::Old`]；要了 deflate、回话认了 ⇒ 读半边边读边解）。每一行各等至多 `within`。
/// 写半边在写完 attach 行那一刻就停住（[`split_and_park`]）。attach 行没写出去（链路已断）照读第一行：小中继的拒绝行先于断开。
pub async fn handshake<S>(
    mut stream: S,
    tz: Option<&str>,
    mine: Option<&str>,
    watch: Option<WatchAsk>,
    deflate: bool,
    within: Duration,
) -> Result<Attached<S>, AttachFail>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let sent = async {
        stream
            .write_all(line_of(tz, mine, watch.clone(), deflate, false).as_bytes())
            .await?;
        stream.flush().await
    }
    .await;
    let (rd, writer) = split_and_park(stream);
    let mut reader = BufReader::new(rd);
    let first = line_within(&mut reader, true, within).await;
    if let Ok(first) = &first {
        if let Some(reason) = relay_refusal(first) {
            return Err(AttachFail::Refused(reason));
        }
    }
    if let Err(e) = sent {
        return Err(AttachFail::Cut {
            hello: false,
            said: copy_text(
                "rsRemoteResident.handshake.attachNotSent",
                &[("why", &copy_core::io_reason(e.kind()))],
            ),
            raw: e.to_string(),
        });
    }
    let first = first?;
    let hello = Hello::parse(&first).ok_or_else(|| AttachFail::NotOurs(first.clone()))?;
    let reply = line_within(&mut reader, false, within).await?;
    let (relation, deflated) = reply_or_old(&reply)?;
    Ok(Attached {
        reader: Downstream::new(reader, deflate && deflated),
        writer,
        hello,
        relation: if mine.is_some() {
            relation
        } else {
            Relation::Incomparable
        },
        // 那台知道的只有 id（attach 行只带这一样）。
        carried: watch.map(|w| WatchAsk {
            sids: w.sids,
            ..WatchAsk::default()
        }),
    })
}

#[cfg(test)]
#[path = "../../../tests/comms/resident-client/attach_tests.rs"]
mod tests;
