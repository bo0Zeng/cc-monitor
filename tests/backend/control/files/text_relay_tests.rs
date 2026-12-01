//! 本机后端代窗口存大文本与拉图：替身那台在内存里（暂存区 · 盘 · 逐块读），存下去的逐字节等于交进来的那几段拼起来、
//! 期望摘要不符照那台的 `stale` 拒、盘上不动；拉一份过上限的停在上限、说那一句；段号接不上 ⇒ `bad_args`。

use super::*;
use cmd_wire::files::{
    to_hex, FilesStageChunkReply, ReadChunkReply, Sha256Expect, Sha256Hex, WirePath,
};
use cmd_wire::frame::Answer;
use sha2::Digest as _;
use std::collections::HashMap;
use std::sync::Mutex as StdMutex;

fn sha(b: &[u8]) -> String {
    to_hex(&sha2::Sha256::digest(b))
}

/// 替身那台：盘（路径 ⇒ 字节）· 暂存区（键 ⇒ 逐块）· 问了几回 `files-read-chunk` · 第几块起暂存不进。
#[derive(Default)]
struct Box_ {
    disk: StdMutex<HashMap<String, Vec<u8>>>,
    staged: StdMutex<HashMap<String, Vec<Vec<u8>>>>,
    reads: StdMutex<usize>,
    fail_stage_at: Option<u64>,
}

impl Far for Box_ {
    fn ask<'a>(
        &'a self,
        cmd: &'static str,
        args: serde_json::Value,
        body: Option<Vec<u8>>,
    ) -> Fut<'a, Result<Answer, Said>> {
        Box::pin(async move {
            let data = |v: serde_json::Value| Answer {
                data: Some(v),
                body: None,
            };
            match cmd {
                "files-stage-chunk" => {
                    let seq = args["seq"].as_u64().unwrap();
                    if self.fail_stage_at == Some(seq) {
                        return Err(Said::new("io_failed", "盘满了".to_string()));
                    }
                    let key = args["key"].as_str().unwrap().to_string();
                    let body = body.expect("块跟在那一行后面");
                    let n = body.len() as u64;
                    self.staged
                        .lock()
                        .unwrap()
                        .entry(key)
                        .or_default()
                        .push(body);
                    Ok(data(
                        serde_json::to_value(FilesStageChunkReply { bytes: n }).unwrap(),
                    ))
                }
                "files-commit-text" => {
                    let path = format!(
                        "{}/{}",
                        args["root"].as_str().unwrap(),
                        args["rel"].as_str().unwrap()
                    );
                    let key = args["key"].as_str().unwrap();
                    let whole: Vec<u8> = self
                        .staged
                        .lock()
                        .unwrap()
                        .remove(key)
                        .unwrap_or_default()
                        .concat();
                    assert_eq!(args["bytes"].as_u64().unwrap(), whole.len() as u64);
                    let mut disk = self.disk.lock().unwrap();
                    let now = disk.get(&path).cloned().unwrap_or_default();
                    if args["expect"]["sha256"].as_str().unwrap() != sha(&now) {
                        return Err(Said::new("stale", "盘上那份已经变了".to_string()));
                    }
                    let reply = FilesWrittenReply {
                        path: WirePath::from(path.as_str()),
                        bytes: whole.len() as u64,
                        sha256: Sha256Hex(sha(&whole)),
                    };
                    disk.insert(path, whole);
                    Ok(data(serde_json::to_value(reply).unwrap()))
                }
                "files-read-chunk" => {
                    *self.reads.lock().unwrap() += 1;
                    let path = args["path"].as_str().unwrap();
                    let off = args["offset"].as_u64().unwrap() as usize;
                    let len = args["len"].as_u64().unwrap() as usize;
                    let disk = self.disk.lock().unwrap();
                    let all = disk.get(path).cloned().unwrap_or_default();
                    let to = (off + len).min(all.len());
                    let chunk = all[off.min(to)..to].to_vec();
                    let reply = ReadChunkReply {
                        path: WirePath::from(path),
                        offset: off as u64,
                        size: all.len() as u64,
                        eof: to == all.len(),
                        content: Vec::new(),
                    };
                    Ok(Answer {
                        data: Some(serde_json::to_value(reply).unwrap()),
                        body: Some(chunk),
                    })
                }
                other => panic!("替身那台没备这一问：{other}"),
            }
        })
    }
}

/// 一份装不进一行的文本（过两段，末段不满）。
fn big_text() -> Vec<u8> {
    (0..(2 * RELAY_PART + 12_345))
        .map(|i| b"abcdefghij\n"[i % 11])
        .collect()
}

/// 窗口那一侧：按 RELAY_PART 截段逐段交进来。
fn send_parts(ticket: &str, content: &[u8]) -> u64 {
    let mut n = 0;
    for (seq, part) in content.chunks(RELAY_PART).enumerate() {
        text_part(FilesTextPartReq {
            ticket: ticket.to_string(),
            seq: seq as u64,
            content: part.to_vec(),
        })
        .unwrap();
        n += 1;
    }
    n
}

fn save_req(ticket: &str, parts: u64, bytes: u64, expect: &str) -> FilesTextSaveReq {
    FilesTextSaveReq {
        ticket: ticket.to_string(),
        machine: Machine::local(),
        root: WirePath::from("/home/u"),
        rel: WirePath::from("big.txt"),
        parts,
        bytes,
        expect: Sha256Expect {
            sha256: Sha256Hex(expect.to_string()),
        },
    }
}

fn run<T>(f: impl Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(f)
}

#[test]
fn a_text_too_big_for_one_line_lands_byte_for_byte() {
    let far = Box_::default();
    far.disk
        .lock()
        .unwrap()
        .insert("/home/u/big.txt".into(), b"old".to_vec());
    let content = big_text();
    let parts = send_parts("t-save-1", &content);
    assert!(parts > 1, "要过不止一段");
    let got = run(text_save(
        save_req("t-save-1", parts, content.len() as u64, &sha(b"old")),
        &far,
    ))
    .unwrap();
    assert_eq!(far.disk.lock().unwrap()["/home/u/big.txt"], content);
    assert_eq!(got.sha256.0, sha(&content));
    assert_eq!(got.bytes, content.len() as u64);
    // 交过一次就忘：同一张票再存 ⇒ 没这张票。
    let again = run(text_save(
        save_req("t-save-1", parts, content.len() as u64, &sha(&content)),
        &far,
    ));
    assert_eq!(again.unwrap_err().code.as_deref(), Some("bad_args"));
}

#[test]
fn a_stale_expect_is_refused_and_the_disk_is_untouched() {
    let far = Box_::default();
    far.disk
        .lock()
        .unwrap()
        .insert("/home/u/big.txt".into(), b"changed meanwhile".to_vec());
    let content = big_text();
    let parts = send_parts("t-save-2", &content);
    let err = run(text_save(
        save_req(
            "t-save-2",
            parts,
            content.len() as u64,
            &sha(b"what the window read"),
        ),
        &far,
    ))
    .unwrap_err();
    assert_eq!(err.code.as_deref(), Some("stale"));
    assert_eq!(
        far.disk.lock().unwrap()["/home/u/big.txt"],
        b"changed meanwhile".to_vec()
    );
}

#[test]
fn a_chunk_that_does_not_land_names_which_one_and_no_commit_is_sent() {
    let far = Box_ {
        fail_stage_at: Some(2),
        ..Box_::default()
    };
    far.disk
        .lock()
        .unwrap()
        .insert("/home/u/big.txt".into(), b"old".to_vec());
    let content = big_text();
    let parts = send_parts("t-save-3", &content);
    let err = run(text_save(
        save_req("t-save-3", parts, content.len() as u64, &sha(b"old")),
        &far,
    ))
    .unwrap_err();
    let total = content.len().div_ceil(chunk_core::CHUNK).to_string();
    let want = copy_text(
        "beFilesText.chunkFailed.notice",
        &[("seq", "3"), ("total", &total), ("why", "盘满了")],
    );
    assert_eq!(err.said, want);
    assert_eq!(err.code.as_deref(), Some("io_failed"));
    assert_eq!(far.disk.lock().unwrap()["/home/u/big.txt"], b"old".to_vec());
}

#[test]
fn parts_must_come_in_order_and_add_up() {
    let t = "t-order";
    text_part(FilesTextPartReq {
        ticket: t.into(),
        seq: 0,
        content: b"ab".to_vec(),
    })
    .unwrap();
    let skipped = text_part(FilesTextPartReq {
        ticket: t.into(),
        seq: 2,
        content: b"cd".to_vec(),
    });
    assert_eq!(skipped.unwrap_err().code.as_deref(), Some("bad_args"));
    let next = text_part(FilesTextPartReq {
        ticket: t.into(),
        seq: 1,
        content: b"cd".to_vec(),
    })
    .unwrap();
    assert_eq!(next.bytes, 4);
    // 段数对不上 ⇒ 拒，攒的留着；对上了照存。
    let far = Box_::default();
    far.disk
        .lock()
        .unwrap()
        .insert("/home/u/big.txt".into(), Vec::new());
    let wrong = run(text_save(save_req(t, 3, 4, &sha(b"")), &far));
    assert_eq!(wrong.unwrap_err().code.as_deref(), Some("bad_args"));
    run(text_save(save_req(t, 2, 4, &sha(b"")), &far)).unwrap();
    assert_eq!(
        far.disk.lock().unwrap()["/home/u/big.txt"],
        b"abcd".to_vec()
    );
}

#[test]
fn a_picture_over_the_cap_stops_at_the_cap_and_says_so() {
    let far = Box_::default();
    let pic: Vec<u8> = (0..(10 * chunk_core::CHUNK)).map(|i| i as u8).collect();
    far.disk.lock().unwrap().insert("/p/big.png".into(), pic);
    let cap = (3 * chunk_core::CHUNK) as u64;
    let err = run(pull(
        FilesPullReq {
            ticket: "t-pull-1".into(),
            machine: Machine::local(),
            path: WirePath::from("/p/big.png"),
            cap,
        },
        &far,
    ))
    .unwrap_err();
    assert_eq!(err.code.as_deref(), Some("too_large"));
    assert_eq!(
        err.said,
        copy_text(
            "rsFilewinPicture.read.grew",
            &[("limit", &copy_core::size_text(cap))]
        )
    );
    // 过了上限那一块就停：不往下读。
    assert_eq!(*far.reads.lock().unwrap(), 4);
    let none = pull_part(&FilesPullPartReq {
        ticket: "t-pull-1".into(),
        seq: 0,
    });
    assert_eq!(none.unwrap_err().code.as_deref(), Some("bad_args"));
}

#[test]
fn a_pulled_picture_comes_back_in_parts_byte_for_byte() {
    let far = Box_::default();
    let pic: Vec<u8> = (0..(RELAY_PART + 777)).map(|i| (i * 7) as u8).collect();
    far.disk
        .lock()
        .unwrap()
        .insert("/p/ok.png".into(), pic.clone());
    let got = run(pull(
        FilesPullReq {
            ticket: "t-pull-2".into(),
            machine: Machine::local(),
            path: WirePath::from("/p/ok.png"),
            cap: 32 * 1024 * 1024,
        },
        &far,
    ))
    .unwrap();
    assert_eq!(got.bytes, pic.len() as u64);
    assert_eq!(got.parts, 2);
    let mut back = Vec::new();
    for seq in 0..got.parts {
        let p = pull_part(&FilesPullPartReq {
            ticket: "t-pull-2".into(),
            seq,
        })
        .unwrap();
        assert_eq!(p.seq, seq);
        back.extend_from_slice(&p.content);
    }
    assert_eq!(back, pic);
    // 最后一段交出去就忘。
    let gone = pull_part(&FilesPullPartReq {
        ticket: "t-pull-2".into(),
        seq: 0,
    });
    assert_eq!(gone.unwrap_err().code.as_deref(), Some("bad_args"));
}
