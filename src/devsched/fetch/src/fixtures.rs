//! 测试用（feature `fixtures`，只给测试开）：现造各种档与一个回环 HTTP 服务。夹具不靠这台装了 tar · zip · zstd 什么程序。

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use sha2::{Digest, Sha256};

/// 档里的一项。
#[derive(Debug, Clone)]
pub enum Item<'a> {
    /// 路径 · 权限 · 内容
    File(&'a str, u32, &'a [u8]),
    /// 路径 · 指向
    Link(&'a str, &'a str),
    /// 硬链接：路径 · 指着档里的哪一项
    Hard(&'a str, &'a str),
}

pub fn sha256(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

/// 不压缩的 tar。
pub fn tar(items: &[Item]) -> Vec<u8> {
    let mut b = tar::Builder::new(Vec::new());
    for it in items {
        let mut h = tar::Header::new_gnu();
        match it {
            Item::File(p, mode, data) => {
                h.set_entry_type(tar::EntryType::Regular);
                h.set_size(data.len() as u64);
                h.set_mode(*mode);
                b.append_data(&mut h, p, *data).unwrap();
            }
            Item::Link(p, to) => {
                h.set_entry_type(tar::EntryType::Symlink);
                h.set_size(0);
                h.set_mode(0o777);
                b.append_link(&mut h, p, to).unwrap();
            }
            Item::Hard(p, to) => {
                h.set_entry_type(tar::EntryType::Link);
                h.set_size(0);
                h.set_mode(0o644);
                b.append_link(&mut h, p, to).unwrap();
            }
        }
    }
    b.into_inner().unwrap()
}

pub fn tar_gz(items: &[Item]) -> Vec<u8> {
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    e.write_all(&tar(items)).unwrap();
    e.finish().unwrap()
}

pub fn tar_xz(items: &[Item]) -> Vec<u8> {
    let raw = tar(items);
    let mut out = Vec::new();
    lzma_rs::xz_compress(&mut &raw[..], &mut out).unwrap();
    out
}

/// zip（deflate；权限写进外部属性）。硬链接 zip 里没有，不认。
pub fn zip(items: &[Item]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for it in items {
        match it {
            Item::File(p, mode, data) => {
                let o = zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Deflated)
                    .unix_permissions(*mode);
                w.start_file(*p, o).unwrap();
                w.write_all(data).unwrap();
            }
            Item::Link(p, to) => {
                w.add_symlink(*p, *to, zip::write::SimpleFileOptions::default())
                    .unwrap();
            }
            Item::Hard(..) => panic!("zip 里没有硬链接"),
        }
    }
    w.finish().unwrap().into_inner()
}

/// `.conda`：zip（不压缩）里一份 `pkg-<名>.tar.zst`、一份 `info-<名>.tar.zst`。
pub fn conda(name: &str, pkg: &[Item], info: &[Item]) -> Vec<u8> {
    let zst = |items: &[Item]| {
        ruzstd::encoding::compress_to_vec(
            &tar(items)[..],
            ruzstd::encoding::CompressionLevel::Fastest,
        )
    };
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let o =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    w.start_file(format!("pkg-{name}.tar.zst"), o).unwrap();
    w.write_all(&zst(pkg)).unwrap();
    w.start_file(format!("info-{name}.tar.zst"), o).unwrap();
    w.write_all(&zst(info)).unwrap();
    w.finish().unwrap().into_inner()
}

/// 回环 HTTP 服务：照路径回那几份；没有的回 404。丢掉就停。
pub struct Server {
    pub base: String,
    stop: Arc<AtomicBool>,
    port: u16,
}

impl Server {
    pub fn start(files: &[(&str, Vec<u8>)]) -> Server {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let files: BTreeMap<String, Vec<u8>> = files
            .iter()
            .map(|(p, b)| (format!("/{}", p.trim_start_matches('/')), b.clone()))
            .collect();
        let stop = Arc::new(AtomicBool::new(false));
        let s = stop.clone();
        std::thread::spawn(move || {
            for c in l.incoming() {
                if s.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(mut c) = c else { continue };
                let mut r = BufReader::new(c.try_clone().unwrap());
                let mut first = String::new();
                if r.read_line(&mut first).is_err() {
                    continue;
                }
                // 读完请求头
                loop {
                    let mut l = String::new();
                    if r.read_line(&mut l).unwrap_or(0) == 0 || l == "\r\n" || l == "\n" {
                        break;
                    }
                }
                let path = first.split_whitespace().nth(1).unwrap_or("").to_string();
                let _ = match files.get(&path) {
                    Some(b) => c
                        .write_all(
                            format!(
                                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                b.len()
                            )
                            .as_bytes(),
                        )
                        .and_then(|_| c.write_all(b)),
                    None => c.write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    ),
                };
                let _ = c.flush();
                let mut sink = [0u8; 1];
                let _ = c.shutdown(std::net::Shutdown::Write);
                let _ = r.read(&mut sink);
            }
        });
        Server {
            base: format!("http://127.0.0.1:{port}"),
            stop,
            port,
        }
    }

    pub fn url(&self, p: &str) -> String {
        format!("{}/{}", self.base, p.trim_start_matches('/'))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // 叫醒 accept
        let _ = std::net::TcpStream::connect(("127.0.0.1", self.port));
    }
}
