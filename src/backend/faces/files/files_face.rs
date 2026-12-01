//! 文件管理那一族里读的那几条（`files-ls` · `-stat` · `-find` …）：入参 · 回包是 `cmd_wire::files` 的类型，本体在 `files/`（只经 [`backend_files::answer`] 那一扇门）。
//!
//! 住入方向而不住 `faces/`：文件管理那一块是独立的包，它的 `pub` 项只给命令那一层用（谁读哪一项由 `pub_reader_registry` 数着）。
//! 也不住命令表那一份族文件：那一份还递删会话的窄口（够得到原生那一侧），本体所在的文件要只够得到文件管理那一块。

use crate::common::said::Said;
use crate::wire::typed::{self, codes, Codes, Command, Cx};
use cmd_wire::files as wire;

/// 读的那几条共用：问本体，失败收进这一条的码表（原话跟着那一句走）。
fn ask<A: backend_files::Ask, E: Codes>(
    req: A,
    cx: &Cx,
    fallback: fn(Said) -> E,
) -> Result<A::Reply, E> {
    backend_files::answer(req, &cx.tz).map_err(|f| {
        typed::of_fail(
            {
                let code = cmd_wire::failed::Failed::code_or_fallback(f.code.clone());
                crate::common::said::Said::new(&code, f)
            },
            fallback,
        )
    })
}

/// 资产域那扇门（`doors::LocalFiles`）问读的那几样：同一个本体，失败整份交（码 · 那一句 · 原话；不过这一条的码表：门不是帧面）。
pub fn in_process<A: backend_files::Ask>(req: A) -> Result<A::Reply, Said> {
    backend_files::answer(req, &Default::default()).map_err(crate::common::door::said_of)
}

/// 正被浏览的目录有了动静的通道（流的 tap 订它推 `changed {files_dir}`）：经这一扇门交出去，tap 不伸进文件管理那一块。
pub fn dir_changes() -> tokio::sync::broadcast::Receiver<String> {
    backend_files::dir_changes()
}

codes! {
    /// `files-ls` 的码。
    pub enum FilesLsErr {
        /// 路径是空的。
        BadPath = "bad_path",
        /// 没有权限列这个目录。
        Denied = "denied",
        /// 那不是一个目录。
        NotDir = "not_dir",
        /// 那个目录不在。
        NotFound = "not_found",
        /// 打不开（别的原因，原话进详情）。
        Unreadable = "unreadable",
    }
}

/// `files-ls`：列一个目录的直接子项。
pub struct FilesLs;

impl Command for FilesLs {
    typed::by_call!(wire::LsReq);
    type Err = FilesLsErr;
}

impl crate::wire::typed::Handle for FilesLs {
    type Needs = crate::wire::typed::needs::Nothing;
    fn run(
        req: wire::LsReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<wire::LsReply, FilesLsErr>> + Send + 'static {
        let (cx, ()) = cx.split();
        async move {
            let cx = &cx;

            ask(req, cx, FilesLsErr::BadArgs)
        }
    }
}

codes! {
    /// `files-stat` 的码。
    pub enum FilesStatErr {
        /// 路径是空的。
        BadPath = "bad_path",
        /// 读不到元数据。
        Unreadable = "unreadable",
    }
}

/// `files-stat`：一个路径的元数据（跟链接）。
pub struct FilesStat;

impl Command for FilesStat {
    typed::by_call!(wire::StatReq);
    type Err = FilesStatErr;
}

impl crate::wire::typed::Handle for FilesStat {
    type Needs = crate::wire::typed::needs::Nothing;
    fn run(
        req: wire::StatReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<wire::StatReply, FilesStatErr>> + Send + 'static
    {
        let (cx, ()) = cx.split();
        async move {
            let cx = &cx;

            ask(req, cx, FilesStatErr::BadArgs)
        }
    }
}

codes! {
    /// `files-find` 的码。
    pub enum FilesFindErr {
        /// `under` 是空的。
        BadPath = "bad_path",
        /// 搜索词解析不了。
        BadQuery = "bad_query",
        /// 同一个搜索框来了更新的一趟。
        Superseded = "superseded",
    }
}

/// `files-find`：在常驻索引里查。
pub struct FilesFind;

impl Command for FilesFind {
    typed::by_call!(wire::FindReq);
    type Err = FilesFindErr;
}

impl crate::wire::typed::Handle for FilesFind {
    type Needs = crate::wire::typed::needs::Nothing;
    fn run(
        req: wire::FindReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<wire::FindReply, FilesFindErr>> + Send + 'static
    {
        let (cx, ()) = cx.split();
        async move {
            let cx = &cx;

            ask(req, cx, FilesFindErr::BadArgs)
        }
    }
}

codes! {
    /// `files-index-status` 的码。
    pub enum FilesIndexStatusErr {
    }
}

/// `files-index-status`：索引的新鲜度 · 条目数 · 常驻字节 · 声明的重走周期。
pub struct FilesIndexStatus;

impl Command for FilesIndexStatus {
    typed::by_call!(wire::IndexStatusReq);
    const TAKES_INPUT: bool = false;
    type Err = FilesIndexStatusErr;
}

impl crate::wire::typed::Handle for FilesIndexStatus {
    type Needs = crate::wire::typed::needs::Nothing;
    fn run(
        req: wire::IndexStatusReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<wire::IndexStatusReply, FilesIndexStatusErr>>
           + Send
           + 'static {
        let (cx, ()) = cx.split();
        async move {
            let cx = &cx;

            ask(req, cx, FilesIndexStatusErr::BadArgs)
        }
    }
}

codes! {
    /// `files-menu` 的码。
    pub enum FilesMenuErr {
    }
}

/// `files-menu`：桌面文件窗口选中这几项 ⇒ 那一份菜单成品（右键菜单那几组 · 十四件每件此刻的样子）。寻址本机，不碰盘。
pub struct FilesMenu;

impl Command for FilesMenu {
    typed::by_call!(wire::FilesMenuReq);
    type Err = FilesMenuErr;
}

impl crate::wire::typed::Handle for FilesMenu {
    type Needs = crate::wire::typed::needs::Nothing;
    fn run(
        req: wire::FilesMenuReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<wire::DeskMenu, FilesMenuErr>> + Send + 'static
    {
        let (cx, ()) = cx.split();
        async move {
            let cx = &cx;

            ask(req, cx, FilesMenuErr::BadArgs)
        }
    }
}

codes! {
    /// `files-index-rebuild` 的码。
    pub enum FilesIndexRebuildErr {
        /// 另一趟正在走。
        AlreadyRebuilding = "already_rebuilding",
        /// 路径是空的。
        BadPath = "bad_path",
        /// 没给路径，这台也说不出家目录。
        NoHome = "no_home",
        /// 根读不进去（常驻那一份不动）。
        Unreadable = "unreadable",
    }
}

/// `files-index-rebuild`：重建常驻文件名索引：走一遍，做完返回。
pub struct FilesIndexRebuild;

impl Command for FilesIndexRebuild {
    typed::by_call!(wire::RebuildReq);
    type Err = FilesIndexRebuildErr;
}

impl crate::wire::typed::Handle for FilesIndexRebuild {
    type Needs = crate::wire::typed::needs::Nothing;
    fn run(
        req: wire::RebuildReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<wire::RebuildReply, FilesIndexRebuildErr>>
           + Send
           + 'static {
        let (cx, ()) = cx.split();
        async move {
            let cx = &cx;

            ask(req, cx, FilesIndexRebuildErr::BadArgs)
        }
    }
}

codes! {
    /// `files-browse` 的码。
    pub enum FilesBrowseErr {
        /// 名单里有一项是空的。
        BadPath = "bad_path",
    }
}

/// `files-browse`：用户此刻在看哪几个目录（整份名单）。
pub struct FilesBrowse;

impl Command for FilesBrowse {
    typed::by_call!(wire::BrowseReq);
    type Err = FilesBrowseErr;
}

/// `files-browse` 的本体：名单记在**本连接**名下（`conn` ＝ 读循环那一份连接号），帧面硬臂交进阻塞池调它。
pub fn browse(conn: u64, req: wire::BrowseReq) -> Result<wire::BrowseReply, FilesBrowseErr> {
    backend_files::browse(conn, req).map_err(|f| {
        typed::of_fail(
            {
                let code = cmd_wire::failed::Failed::code_or_fallback(f.code.clone());
                crate::common::said::Said::new(&code, f)
            },
            FilesBrowseErr::BadArgs,
        )
    })
}

/// 本连接交的浏览名单跟着它走：读循环一份，它一丢（连接断了）⇒ 那一份摘掉（别的连接也在看的目录照旧盯着）。
pub struct Browsing(pub u64);

impl Drop for Browsing {
    fn drop(&mut self) {
        backend_files::leave_browsing(self.0);
    }
}

codes! {
    /// `files-read-text` 的码。
    pub enum FilesReadTextErr {
        /// 路径是空的。
        BadPath = "bad_path",
        /// 不是普通文件 · 含 NUL · 不是 UTF-8。
        NotText = "not_text",
        /// 超过这一趟给的上限（整趟拒、不截断）。
        TooLarge = "too_large",
        /// 打不开 · 读到一半断了。
        Unreadable = "unreadable",
    }
}

/// `files-read-text`：读一份文本进编辑器。
pub struct FilesReadText;

impl Command for FilesReadText {
    typed::by_call!(wire::ReadTextReq);
    type Err = FilesReadTextErr;
}

impl crate::wire::typed::Handle for FilesReadText {
    type Needs = crate::wire::typed::needs::Nothing;
    fn run(
        req: wire::ReadTextReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<wire::ReadTextReply, FilesReadTextErr>> + Send + 'static
    {
        let (cx, ()) = cx.split();
        async move {
            let cx = &cx;

            ask(req, cx, FilesReadTextErr::BadArgs)
        }
    }
}

codes! {
    /// `files-read-chunk` 的码。
    pub enum FilesReadChunkErr {
        /// 路径是空的。
        BadPath = "bad_path",
        /// 不是普通文件。
        NotText = "not_text",
        /// 打不开 · 读到一半断了。
        Unreadable = "unreadable",
    }
}

/// `files-read-chunk`：按字节寻址分块读回。
pub struct FilesReadChunk;

impl Command for FilesReadChunk {
    typed::by_call!(wire::ReadChunkReq);
    type Err = FilesReadChunkErr;
    /// 读回的那一块跟在应答那一行后面原样走。
    fn body_out(reply: &mut wire::ReadChunkReply) -> Option<Vec<u8>> {
        use cmd_wire::files::Carries as _;
        Some(reply.take_body())
    }
}

impl crate::wire::typed::Handle for FilesReadChunk {
    type Needs = crate::wire::typed::needs::Nothing;
    fn run(
        req: wire::ReadChunkReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<wire::ReadChunkReply, FilesReadChunkErr>>
           + Send
           + 'static {
        let (cx, ()) = cx.split();
        async move {
            let cx = &cx;

            ask(req, cx, FilesReadChunkErr::BadArgs)
        }
    }
}

codes! {
    /// `files-size` 的码。
    pub enum FilesSizeErr {
        /// 路径是空的。
        BadPath = "bad_path",
        /// 起点读不到。
        Unreadable = "unreadable",
    }
}

/// `files-size`：算一个目录（或文件）有多大。
pub struct FilesSize;

impl Command for FilesSize {
    typed::by_call!(wire::SizeReq);
    type Err = FilesSizeErr;
}

impl crate::wire::typed::Handle for FilesSize {
    type Needs = crate::wire::typed::needs::Nothing;
    fn run(
        req: wire::SizeReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<wire::SizeReply, FilesSizeErr>> + Send + 'static
    {
        let (cx, ()) = cx.split();
        async move {
            let cx = &cx;

            ask(req, cx, FilesSizeErr::BadArgs)
        }
    }
}

codes! {
    /// `files-case` 的码。
    pub enum FilesCaseErr {
        /// 路径是空的。
        BadPath = "bad_path",
    }
}

/// `files-case`：这个目录所在的那块盘比名字折不折大小写。
pub struct FilesCase;

impl Command for FilesCase {
    typed::by_call!(wire::CaseReq);
    type Err = FilesCaseErr;
}

impl crate::wire::typed::Handle for FilesCase {
    type Needs = crate::wire::typed::needs::Nothing;
    fn run(
        req: wire::CaseReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<wire::CaseReply, FilesCaseErr>> + Send + 'static
    {
        let (cx, ()) = cx.split();
        async move {
            let cx = &cx;

            ask(req, cx, FilesCaseErr::BadArgs)
        }
    }
}

codes! {
    /// `files-home` 的码。
    pub enum FilesHomeErr {
        /// 这台说不出家目录，或者说出来的不是绝对路径。
        NoHome = "no_home",
    }
}

/// `files-home`：后端这个用户的家目录。
pub struct FilesHome;

impl Command for FilesHome {
    typed::by_call!(wire::HomeReq);
    const TAKES_INPUT: bool = false;
    type Err = FilesHomeErr;
}

impl crate::wire::typed::Handle for FilesHome {
    type Needs = crate::wire::typed::needs::Nothing;
    fn run(
        req: wire::HomeReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<wire::FilesPathReply, FilesHomeErr>> + Send + 'static
    {
        let (cx, ()) = cx.split();
        async move {
            let cx = &cx;

            ask(req, cx, FilesHomeErr::BadArgs)
        }
    }
}

codes! {
    /// `files-grep` 的码。
    pub enum FilesGrepErr {
        /// 路径是空的。
        BadPath = "bad_path",
        /// 起点读不进去。
        Unreadable = "unreadable",
    }
}

/// `files-grep`：在一个目录底下按内容搜。真异步：`cancel` 丢掉这一份，搜的那一头在下一份文件前收手。
pub struct FilesGrep;

impl Command for FilesGrep {
    typed::by_call!(wire::GrepReq);
    type Err = FilesGrepErr;
}

impl crate::wire::typed::Handle for FilesGrep {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        req: wire::GrepReq,
        _cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<wire::GrepReply, FilesGrepErr> {
        backend_files::answer_grep_cancellable(req)
            .await
            .map_err(|f| {
                typed::of_fail(
                    {
                        let code = cmd_wire::failed::Failed::code_or_fallback(f.code.clone());
                        crate::common::said::Said::new(&code, f)
                    },
                    FilesGrepErr::BadArgs,
                )
            })
    }
}

/// 格目录的样本（登记处那一行 `products` 指着它）：照线上形写一份每格都填 · 每个列表不空 · 带数据的每一种变体各一项的 JSON，
/// 经 [`crate::faces::cells_catalog::from_wire`] 解成回包类型再走查（解不成 ⇒ 那一份样本报洞，格目录判据红）。
/// `files-ls` 的成品：读得起来的一项 ＋ 三道门都不许的一项。
pub fn specimens() -> Vec<crate::faces::cells_catalog::Specimen> {
    let entry = |gates: serde_json::Value| {
        serde_json::json!({"path": "/w/a", "name": "a", "kind": "symlink", "size": 1, "size_text": "1 B",
               "mtime_secs": 1, "mtime_text": "t", "mtime_full": "f", "link_dir": false, "link_to": "file",
               "class": "text", "type_text": "t", "gates": gates, "shown": "~/w/a", "hidden": true})
    };
    vec![crate::faces::cells_catalog::from_wire::<
        cmd_wire::files::LsReply,
    >(serde_json::json!({
        "held": "h", "whole": true, "same": false, "order": ["a", "b"],
        "up": {
            "a": entry(serde_json::json!({"preview": {"text": {"cap": 1, "lang": "rs"}}, "view": {"cap": 1}, "edit": {"cap": 1}})),
            "b": entry(serde_json::json!({"preview": {"no": "n"}, "view": {"no": "n"}, "edit": {"no": "n"}}))
        },
        "head": {"total": 2, "info": {"shown": "~/w", "up": "/", "crumbs": [{"name": "w", "path": "/w"}],
            "truncated": true, "total": 2, "unreadable": 0, "at_home": true, "by": "name", "descending": true,
            "next": "b", "exact": true}},
        "seen": {"atMs": 1, "said": "s"}
    }))]
}
