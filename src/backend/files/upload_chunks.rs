//! 上传的块形：把 `files-stage-chunk` 送进暂存区的块拼成一份暂存件 `<key>.part`，交给原来那条提交。
//!
//! 给非标准 SFTP 起始目录（chroot / `internal-sftp -d`）的机器用：连上时 SFTP `realpath(".")` 与那台后端的 `$HOME` 不一致 ⇒
//! 这台的上传改走后端链路分块写。块的形状与存盘分块同一个（`commit::chunk_name`，`O_EXCL` 一块一份）；拼出来之后与 SFTP 那条路
//! 同一条提交（整份摘要核 · 改名上位 · 不覆盖时先占位）⇒ 落进用户目录的那一下只有一份。
//!
//! 流式拼（一块一块读、写进暂存件），不整份读进内存：上传件没有存盘那条 8 MiB 读上限。每拷完一块就删那一块（暂存区里不叠两份），
//! 同一趟算整份 SHA-256 交给提交（提交照它比，不再把暂存件读一遍）。
//! 失败 ⇒ 删掉自己刚建的暂存件；不论成败都删掉这一键剩下的块（与 `commit_text` 同一条）。拷过的块已经删了：失败之后调用方换一个键从头送。
//! 拼到一半进程没了 ⇒ 留下半份暂存件、块 0 已删：下一次提交当「已拼好」，照整份摘要读一遍核，对不上回 `stale` 并删掉它。
//! 同一键同时两次提交不支持：后来的那一次会把正在拼的当「已拼好」、收掉还没拷的块，两次都不成（前一次缺块 `io_failed`、后一次 `stale`），
//! 目标一个字节不动；键由发块那一方每趟现造，正常不会撞。

use super::commit::{chunk_name, drop_chunks, is_key, STAGING_DIR};
use super::write::{walk_in_root, Last, WriteRefusal};
use crate::files::ContentDigest;
use crate::platform::fs::{Face, Ro};
use copy_core::{copy_text, io_reason, Discard, Why};
use std::path::Path;

/// 把 `<key>.0.chunk` … `<key>.<chunks-1>.chunk` 依次拼成 `<key>.part`（`O_EXCL` 新建），总长必须恰好 `bytes`、不多一块。
/// 拼成 ⇒ 回拼的同一趟算出的整份摘要（提交照它比）。
/// 这一键已经拼过（暂存件在、块 0 不在：上一次提交在上位那一步撞了同名，或拼到一半进程没了）⇒ 不再拼、回 `None`
/// （提交照整份摘要读一遍核）；剩下的块照样收掉。
pub fn assemble_part(
    face: &Face,
    home: &Path,
    key: &str,
    chunks: u64,
    bytes: u64,
) -> Result<Option<String>, WriteRefusal> {
    let dir = home.join(STAGING_DIR);
    let regular = |name: String| {
        is_key(key)
            && walk_in_root(Last::Link, &dir, name)
                .ok()
                .is_some_and(|p| Ro::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_file()))
    };
    if regular(format!("{key}.part")) && !regular(chunk_name(key, 0)) {
        drop_chunks(face, home, key);
        return Ok(None);
    }
    let r = assemble(face, home, key, chunks, bytes, &mut |_| {});
    drop_chunks(face, home, key);
    r.map(Some)
}

/// [`assemble_part`] 拼的那一支；`copied(seq)` 在第 `seq` 块拷完、删掉之后叫一声（判据从这里看暂存区）。
pub(crate) fn assemble(
    face: &Face,
    home: &Path,
    key: &str,
    chunks: u64,
    bytes: u64,
    copied: &mut dyn FnMut(u64),
) -> Result<String, WriteRefusal> {
    use std::io::{Read as _, Write as _};
    if !is_key(key) {
        return Err(WriteRefusal::refused(copy_text(
            "beUploadChunks.args.bad",
            &[("key", key), ("chunks", &chunks.to_string())],
        )));
    }
    let dir = home.join(STAGING_DIR);
    let part =
        walk_in_root(Last::Link, &dir, format!("{key}.part")).map_err(WriteRefusal::refused)?;
    let io = |what: &Path, e: std::io::Error| {
        WriteRefusal::io(
            copy_text(
                "reason.fs.writeFailed",
                &[
                    ("path", &what.display().to_string()),
                    ("why", &io_reason(e.kind())),
                ],
            ),
            &e,
        )
    };
    let mut out = face.create_new(&part).map_err(|e| io(&part, e))?;
    let mut digest = ContentDigest::new();
    let mut total = 0u64;
    let mut fail: Option<WriteRefusal> = None;
    let mut buf = vec![0u8; 64 * 1024];
    'blocks: for seq in 0..chunks {
        let at = match walk_in_root(Last::Link, &dir, chunk_name(key, seq)) {
            Ok(a) => a,
            Err(m) => {
                fail = Some(WriteRefusal::refused(m));
                break;
            }
        };
        // 不跟链接地看一眼：块必须是一份普通文件（链接不是我们放的一块）。
        if !Ro::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_file()) {
            fail = Some(WriteRefusal::Io(copy_text(
                "beUploadChunks.chunk.missing",
                &[("seq", &seq.to_string()), ("chunks", &chunks.to_string())],
            )));
            break;
        }
        let mut src = match Ro::open_nofollow(&at) {
            Ok(f) => f,
            Err(e) => {
                fail = Some(io(&at, e));
                break;
            }
        };
        // 拷的同一趟喂摘要：写进暂存件的字节就是算进摘要的字节。
        loop {
            let n = match src.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => {
                    fail = Some(io(&at, e));
                    break 'blocks;
                }
            };
            if let Err(e) = out.write_all(&buf[..n]) {
                fail = Some(io(&part, e));
                break 'blocks;
            }
            digest.update(&buf[..n]);
            total += n as u64;
        }
        drop(src);
        // 这一块已经进了暂存件：删掉它，暂存区不叠两份（删不掉照旧由 `drop_chunks` · 孤儿扫收）。
        face.delete_file(&at).discard(Why::CleanupAfterFailure);
        copied(seq);
    }
    drop(out);
    let extra = walk_in_root(Last::Link, &dir, chunk_name(key, chunks))
        .is_ok_and(|p| Ro::symlink_metadata(p).is_ok());
    if fail.is_none() && (total != bytes || extra) {
        fail = Some(WriteRefusal::Io(copy_text(
            "beUploadChunks.total.mismatch",
            &[
                ("chunks", &chunks.to_string()),
                ("got", &total.to_string()),
                ("bytes", &bytes.to_string()),
            ],
        )));
    }
    match fail {
        None => Ok(digest.finish()),
        Some(e) => {
            // 只删**我们自己刚建的那一份**（`O_EXCL` 保证它此前不存在）。
            if let Ok(p) = walk_in_root(Last::Link, &dir, format!("{key}.part")) {
                face.delete_file(&p).discard(Why::CleanupAfterFailure); // 剩下的块由 `drop_chunks` 收
            }
            Err(e)
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/backend/files/upload_chunks_tests.rs"]
mod tests;
