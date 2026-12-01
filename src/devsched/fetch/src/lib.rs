//! 下档 · 核 sha256 · 解包 · conda 换前缀：开发调度里只这一处实现，都在那台的节点上做（[`fetch_into_with`]）；
//! 字节或是节点自己下（[`source`]），或是那台下不成时调度端读 [`source`]、经节点连接转过去（[`Fed`]），本机不落盘。
//! 不起任何外部程序（curl · sha256sum · tar · unzip · zstd 一样不用）：HTTPS 走 ureq ＋ rustls，解码全是纯 Rust 的库。
//!
//! 档按后缀认：`.conda`（conda-forge 的包：zip 里套 `pkg-*.tar.zst` 与 `info-*.tar.zst`）· `.tar.gz` · `.tgz` · `.tar.xz` · `.zip`。
//! 出错一律回一句整话：哪一份（url）· 哪一步（下不来 · sha256 不对 · 解不开）· 为什么。

use std::fs;
use std::io::{self, BufReader, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};

pub use devsched_wire::Archive;

#[cfg(any(test, feature = "fixtures"))]
pub mod fixtures;

/// 档的种类（照 url 的后缀）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// conda-forge 的包：解开后还要换前缀（[`fetch_into_with`] 换成这一项在那台的目录）
    Conda,
    TarGz,
    TarXz,
    Zip,
}

/// 认得的后缀（报错时照抄）。
pub const SUFFIXES: &str = ".conda · .tar.gz · .tgz · .tar.xz · .zip";

pub fn kind(url: &str) -> Option<Kind> {
    if url.ends_with(".conda") {
        Some(Kind::Conda)
    } else if url.ends_with(".zip") {
        Some(Kind::Zip)
    } else if url.ends_with(".tar.gz") || url.ends_with(".tgz") {
        Some(Kind::TarGz)
    } else if url.ends_with(".tar.xz") {
        Some(Kind::TarXz)
    } else {
        None
    }
}

/// 下载的整趟时限与连上的时限。
const TIMEOUT_ALL: Duration = Duration::from_secs(1800);
const TIMEOUT_CONNECT: Duration = Duration::from_secs(30);

/// 一份文件的 sha256（小写十六进制）。
pub fn sha256_file(p: &Path) -> io::Result<String> {
    let mut f = fs::File::open(p)?;
    let mut h = Sha256::new();
    io::copy(&mut f, &mut HashW(&mut h))?;
    Ok(hex(&h.finalize()))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

struct HashW<'a>(&'a mut Sha256);
impl Write for HashW<'_> {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.0.update(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
thread_local! {
    /// 测试用：写完之后、核摘要之前对下到的那份做一下（模拟盘上那份跟流过的字节不一样）。
    static AFTER_WRITE: std::cell::Cell<Option<fn(&Path)>> = const { std::cell::Cell::new(None) };
}

/// 一份档的字节从哪来：`https://` · `http://` 经 ureq（代理照环境里的 `https_proxy` 这类变量），`file://` 直接读。
/// 节点自己下读它；那台下不成时调度端也读它、边读边经节点连接把字节转过去（不落盘）。
pub fn source(a: &Archive) -> Result<Box<dyn Read>, String> {
    let fail = |why: String| format!("下不来 {}：{why}", a.url);
    if let Some(p) = a.url.strip_prefix("file://") {
        return fs::File::open(p)
            .map(|f| Box::new(f) as Box<dyn Read>)
            .map_err(|e| fail(e.to_string()));
    }
    if a.url.starts_with("https://") || a.url.starts_with("http://") {
        return http_open(&a.url).map_err(fail);
    }
    Err(fail("只认 https:// · http:// · file://".into()))
}

/// 把 `a` 下到 `dest`（覆盖），见 [`save`]（判据用：照 url 下一份到给定的地方）。
#[cfg(test)]
fn download(a: &Archive, dest: &Path) -> Result<(), String> {
    save(a, &mut *source(a)?, dest)
}

/// 调度端经节点连接送来的一份档：字节一截一截从通道里来，空的一截 ＝ 这一份完了；`Err(为什么)` ＝ 送的那头送不成；
/// 发的那头没了（连接断了）也算没送完。几份档共用一条通道，照声明的先后一份接一份。
pub struct Fed<'a> {
    rx: &'a std::sync::mpsc::Receiver<Result<Vec<u8>, String>>,
    buf: Vec<u8>,
    pos: usize,
    done: bool,
}

impl<'a> Fed<'a> {
    pub fn new(rx: &'a std::sync::mpsc::Receiver<Result<Vec<u8>, String>>) -> Fed<'a> {
        Fed {
            rx,
            buf: Vec::new(),
            pos: 0,
            done: false,
        }
    }
}

impl Read for Fed<'_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        loop {
            if self.pos < self.buf.len() {
                let n = out.len().min(self.buf.len() - self.pos);
                out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
                self.pos += n;
                return Ok(n);
            }
            if self.done {
                return Ok(0);
            }
            match self.rx.recv() {
                Ok(Ok(v)) if v.is_empty() => self.done = true,
                Ok(Ok(v)) => {
                    self.buf = v;
                    self.pos = 0;
                }
                Ok(Err(why)) => return Err(io::Error::other(why)),
                Err(_) => return Err(io::Error::other("连接断了，这一份没送完")),
            }
        }
    }
}

/// 把 `src` 的字节写进 `dest`（覆盖）：写完落盘（`sync_all`：NFS 这类盘写进去的错 —— 配额满 —— 要到落盘才报），
/// 再照盘上那一份核 sha256（核的就是后面要解的那些字节）；读不来 · 写不进 · 对不上 ⇒ 删掉 `dest`、错。
pub fn save(a: &Archive, src: &mut dyn Read, dest: &Path) -> Result<(), String> {
    let fail = |why: String| format!("下不来 {}：{why}", a.url);
    let mut f =
        fs::File::create(dest).map_err(|e| fail(format!("建不了 {}（{e}）", dest.display())))?;
    let r = io::copy(src, &mut f).map_err(|e| e.to_string());
    let r = r.and_then(|_| {
        f.sync_all()
            .map_err(|e| format!("写不进 {}（{e}）", dest.display()))
    });
    drop(f);
    if let Err(why) = r {
        let _ = fs::remove_file(dest);
        return Err(fail(why));
    }
    #[cfg(test)]
    if let Some(f) = AFTER_WRITE.with(|c| c.get()) {
        f(dest);
    }
    let got = match sha256_file(dest) {
        Ok(s) => s,
        Err(e) => {
            let _ = fs::remove_file(dest);
            return Err(fail(format!("读不回 {}（{e}）", dest.display())));
        }
    };
    if got != a.sha256 {
        let _ = fs::remove_file(dest);
        return Err(format!(
            "{} 的 sha256 不对：声明写 {}，下到的是 {got}",
            a.url, a.sha256
        ));
    }
    Ok(())
}

fn http_open(url: &str) -> Result<Box<dyn Read>, String> {
    // 代理照环境（ALL_PROXY · HTTPS_PROXY · HTTP_PROXY 大小写两种与 NO_PROXY，ureq 自己读）；回环地址不走代理
    let host = url.split("://").nth(1).unwrap_or("");
    let loopback = ["127.", "localhost", "[::1]"]
        .iter()
        .any(|p| host.starts_with(p));
    let mut cfg = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT_ALL))
        .timeout_connect(Some(TIMEOUT_CONNECT));
    if loopback {
        cfg = cfg.proxy(None);
    }
    let agent: ureq::Agent = cfg.build().into();
    let resp = agent.get(url).call().map_err(|e| e.to_string())?;
    Ok(Box::new(resp.into_body().into_reader()))
}

/// 解一份 tar 档或 zip 档进 `into`（目录要已在），去掉前 `strip` 层（层数不够的项跳过）；
/// 可执行位 · 符号链接 · 硬链接照原样；名字里带 `..` · 绝对路径、或经档里的符号链接出了 `into` 的拒。`.conda` 走 [`fetch_into_with`]（解完换前缀）。
pub fn unpack(a: &Archive, file: &Path, into: &Path) -> Result<(), String> {
    let fail = |why: String| format!("解不开 {}：{why}", a.url);
    let f = fs::File::open(file).map_err(|e| fail(e.to_string()))?;
    match kind(&a.url) {
        Some(Kind::TarGz) => untar(
            flate2::read::GzDecoder::new(BufReader::new(f)),
            a.strip,
            into,
        )
        .map_err(fail),
        Some(Kind::TarXz) => untar_xz(f, a.strip, into).map_err(fail),
        Some(Kind::Zip) => unzip(f, a.strip, into).map_err(fail),
        Some(Kind::Conda) => Err(fail(".conda 走 unpack_conda（要换前缀）".into())),
        None => Err(fail(format!("认不得的后缀（{SUFFIXES}）"))),
    }
}

/// 解一个 `.conda`：zip 里的 `pkg-*.tar.zst` 解进 `into`，`info-*.tar.zst` 解进 `info_into`（两个目录要已在）。
fn unpack_conda(a: &Archive, file: &Path, into: &Path, info_into: &Path) -> Result<(), String> {
    let fail = |why: String| format!("解不开 {}：{why}", a.url);
    let f = fs::File::open(file).map_err(|e| fail(e.to_string()))?;
    let mut z = zip::ZipArchive::new(BufReader::new(f)).map_err(|e| fail(e.to_string()))?;
    let mut parts = 0;
    for i in 0..z.len() {
        let e = z.by_index(i).map_err(|e| fail(e.to_string()))?;
        let name = e.name().map_err(|e| fail(e.to_string()))?.to_string();
        let dst = if name.starts_with("pkg-") && name.ends_with(".tar.zst") {
            into
        } else if name.starts_with("info-") && name.ends_with(".tar.zst") {
            info_into
        } else {
            continue;
        };
        let zst =
            ruzstd::decoding::StreamingDecoder::new(e).map_err(|e| fail(format!("{name}：{e}")))?;
        untar(zst, 0, dst).map_err(|why| fail(format!("{name}：{why}")))?;
        parts += 1;
    }
    if parts == 0 {
        return Err(fail("里面没有 pkg-*.tar.zst · info-*.tar.zst".into()));
    }
    Ok(())
}

/// 节点那一路：每份照 [`source`] 自己下，见 [`fetch_into_with`]。
pub fn fetch_into(archives: &[Archive], dir: &Path) -> Result<(), String> {
    fetch_into_with(archives, dir, source)
}

/// 清空 `dir`，每份从 `open` 给的字节下进 `dir` 里的临时文件 · 核 · 解（`.conda` 解完照 `info/has_prefix`
/// 把占位前缀换成 `dir` 本身）· 删临时文件；任何一步错 ⇒ 删掉整个 `dir`、回那一句。
/// 字节从哪来（节点自己下 · 调度端经连接送来）只差 `open`，核 · 解 · 换前缀同一条路。
pub fn fetch_into_with<'r>(
    archives: &[Archive],
    dir: &Path,
    mut open: impl FnMut(&Archive) -> Result<Box<dyn Read + 'r>, String>,
) -> Result<(), String> {
    if archives.is_empty() {
        return Err("没有要下的档".into());
    }
    let r = (|| {
        match fs::remove_dir_all(dir) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("清不掉 {}：{e}", dir.display())),
        }
        fs::create_dir_all(dir).map_err(|e| format!("建不了 {}：{e}", dir.display()))?;
        let tmp = dir.join(".devsched-dl");
        for a in archives {
            let mut src = open(a)?;
            save(a, &mut *src, &tmp)?;
            let r = if kind(&a.url) == Some(Kind::Conda) {
                unpack_relocated(a, &tmp, dir)
            } else {
                unpack(a, &tmp, dir)
            };
            let _ = fs::remove_file(&tmp);
            r?;
        }
        Ok(())
    })();
    if r.is_err() {
        let _ = fs::remove_dir_all(dir);
    }
    r
}

/// 解一个 `.conda` 进 `into`、照它的 `info/has_prefix` 把构建时的占位前缀换成 `into`（info 解进旁边的临时目录，用完删）。
fn unpack_relocated(a: &Archive, file: &Path, into: &Path) -> Result<(), String> {
    let work = into.join(".devsched-info");
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).map_err(|e| format!("建不了 {}：{e}", work.display()))?;
    let prefix = into.display().to_string();
    let r = (|| {
        unpack_conda(a, file, into, &work)?;
        let hp = fs::read_to_string(work.join("info/has_prefix")).unwrap_or_default();
        for (ph, binary, rel) in has_prefix_entries(&hp) {
            // 名字出了目录的拒；不是普通文件的（没有 · 符号链接）跳过，不跟链接写到别处
            let Some(r) = stripped(Path::new(&rel), 0)? else {
                continue;
            };
            let p = into.join(r);
            if !fs::symlink_metadata(&p).is_ok_and(|m| m.is_file()) {
                continue;
            }
            let Ok(data) = fs::read(&p) else {
                continue;
            };
            let new = relocate(&data, ph.as_bytes(), prefix.as_bytes(), binary)
                .map_err(|e| format!("换不了 {} 里 {rel} 的前缀：{e}", a.url))?;
            fs::write(&p, new).map_err(|e| format!("写不了 {rel}：{e}"))?;
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&work);
    r
}

/// 照 conda 的办法换前缀：文本照换；二进制在占位前缀所在的那个 C 字符串里换、末尾补 NUL 保长度（新前缀比占位长 ⇒ 错）。
pub fn relocate(
    data: &[u8],
    placeholder: &[u8],
    prefix: &[u8],
    binary: bool,
) -> Result<Vec<u8>, String> {
    if placeholder.is_empty() {
        return Ok(data.to_vec());
    }
    if binary && prefix.len() > placeholder.len() {
        return Err(format!(
            "新前缀（{} 字节）比构建时的占位前缀（{} 字节）长，二进制里换不了",
            prefix.len(),
            placeholder.len()
        ));
    }
    let find = |from: usize| {
        data[from..]
            .windows(placeholder.len())
            .position(|w| w == placeholder)
            .map(|p| p + from)
    };
    let replace_all = |seg: &[u8]| {
        let mut o = Vec::with_capacity(seg.len());
        let mut i = 0;
        while i < seg.len() {
            if seg[i..].starts_with(placeholder) {
                o.extend_from_slice(prefix);
                i += placeholder.len();
            } else {
                o.push(seg[i]);
                i += 1;
            }
        }
        o
    };
    if !binary {
        return Ok(replace_all(data));
    }
    let mut out = Vec::with_capacity(data.len());
    let mut i = 0;
    while let Some(p) = find(i) {
        out.extend_from_slice(&data[i..p]);
        let end = data[p..]
            .iter()
            .position(|b| *b == 0)
            .map_or(data.len(), |e| p + e);
        let mut seg = replace_all(&data[p..end]);
        seg.resize(end - p, 0);
        out.extend_from_slice(&seg);
        i = end;
    }
    out.extend_from_slice(&data[i..]);
    Ok(out)
}

/// `info/has_prefix` 一行：`<占位前缀> <text|binary> <路径>`；只写路径的老格式 ⇒ 老占位、文本。
fn has_prefix_entries(text: &str) -> Vec<(String, bool, String)> {
    text.lines()
        .filter_map(|l| {
            let w: Vec<&str> = l.split_whitespace().collect();
            match w.as_slice() {
                [ph, mode, path] => Some((ph.to_string(), *mode == "binary", path.to_string())),
                [path] => Some((
                    "/opt/anaconda1anaconda2anaconda3".into(),
                    false,
                    path.to_string(),
                )),
                _ => None,
            }
        })
        .collect()
}

// ════════════════ tar ════════════════

/// 去掉前 `strip` 层；层数不够 ⇒ None（跳过这一项）；带 `..` · 根 · 前缀的 ⇒ 错。
fn stripped(p: &Path, strip: u32) -> Result<Option<PathBuf>, String> {
    let mut out = PathBuf::new();
    let mut n = 0;
    for c in p.components() {
        match c {
            Component::CurDir => continue,
            Component::Normal(s) => {
                if n >= strip {
                    out.push(s);
                }
                n += 1;
            }
            _ => return Err(format!("{} 出了目录", p.display())),
        }
    }
    Ok((!out.as_os_str().is_empty()).then_some(out))
}

/// `into` 底下这一项要写的地方：上层目录建好，且（经符号链接）还在 `into` 里。
fn place(into: &Path, rel: &Path) -> Result<PathBuf, String> {
    let dst = into.join(rel);
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("建不了 {}：{e}", parent.display()))?;
        let root = into
            .canonicalize()
            .map_err(|e| format!("{}：{e}", into.display()))?;
        let real = parent
            .canonicalize()
            .map_err(|e| format!("{}：{e}", parent.display()))?;
        if !real.starts_with(&root) {
            return Err(format!("{} 经符号链接出了目录", rel.display()));
        }
    }
    Ok(dst)
}

fn untar(r: impl Read, strip: u32, into: &Path) -> Result<(), String> {
    use tar::EntryType as T;
    let mut ar = tar::Archive::new(r);
    // 只留 rwx 位（不带 setuid 这类），与 zip 那一路一样
    ar.set_preserve_permissions(false);
    ar.set_preserve_mtime(true);
    ar.set_unpack_xattrs(false);
    let entries = ar.entries().map_err(|e| e.to_string())?;
    for e in entries {
        let mut e = e.map_err(|e| e.to_string())?;
        let ty = e.header().entry_type();
        if !matches!(
            ty,
            T::Regular | T::Continuous | T::Directory | T::Symlink | T::Link
        ) {
            continue;
        }
        let path = e.path().map_err(|e| e.to_string())?.into_owned();
        let Some(rel) = stripped(&path, strip)? else {
            continue;
        };
        let dst = place(into, &rel)?;
        if ty == T::Link {
            // 硬链接：指的那一份也照同样的层数去掉、在 `into` 里找
            let target = e
                .link_name()
                .map_err(|e| e.to_string())?
                .ok_or_else(|| format!("{} 是硬链接却没写指向", path.display()))?
                .into_owned();
            let Some(trel) = stripped(&target, strip)? else {
                return Err(format!(
                    "{} 指向的 {} 不在解开的范围里",
                    path.display(),
                    target.display()
                ));
            };
            let src = into.join(trel);
            // 指向的那一份也要（经符号链接）还在 `into` 里，且是普通文件
            let inside = fs::symlink_metadata(&src).is_ok_and(|m| m.is_file())
                && src
                    .canonicalize()
                    .ok()
                    .zip(into.canonicalize().ok())
                    .is_some_and(|(s, root)| s.starts_with(root));
            if !inside {
                return Err(format!(
                    "{} 指向的 {} 出了目录或不是文件",
                    path.display(),
                    target.display()
                ));
            }
            let _ = fs::remove_file(&dst);
            fs::hard_link(&src, &dst)
                .or_else(|_| fs::copy(&src, &dst).map(|_| ()))
                .map_err(|e| format!("{}：{e}", path.display()))?;
            continue;
        }
        // 已有的同名符号链接先删（目录项也是）：不顺着旧的符号链接写出去、改外面的权限；同名文件也删
        if fs::symlink_metadata(&dst)
            .is_ok_and(|m| m.file_type().is_symlink() || (!m.is_dir() && ty != T::Directory))
        {
            let _ = fs::remove_file(&dst);
        }
        e.unpack(&dst)
            .map_err(|err| format!("{}：{err}", path.display()))?;
    }
    Ok(())
}

/// `.tar.xz`：一条线程解 xz 进管道，这边从管道读 tar。
fn untar_xz(f: fs::File, strip: u32, into: &Path) -> Result<(), String> {
    let (pr, mut pw) = io::pipe().map_err(|e| e.to_string())?;
    let dec = std::thread::Builder::new()
        .stack_size(4 << 20)
        .spawn(move || {
            let r = lzma_rs::xz_decompress(&mut BufReader::new(f), &mut pw);
            drop(pw);
            r
        })
        .map_err(|e| format!("起不了解 xz 的线程：{e}"))?;
    let mut pr = pr;
    let r = untar(&mut pr, strip, into);
    // tar 读到结束块就停：把剩下的读完，解 xz 那头才写得完；tar 错了就关掉读端，那头随即写失败退出
    if r.is_ok() {
        let _ = io::copy(&mut pr, &mut io::sink());
    }
    drop(pr);
    let x = dec.join().map_err(|_| "解 xz 的线程崩了".to_string())?;
    match (r, x) {
        // tar 那一步的原因在前（它错了，xz 那头的「管道断了」只是跟着来的）
        (Err(e), _) => Err(e),
        (Ok(()), Err(e)) => Err(format!("xz：{e}")),
        (Ok(()), Ok(())) => Ok(()),
    }
}

// ════════════════ zip ════════════════

fn unzip(f: fs::File, strip: u32, into: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let mut z = zip::ZipArchive::new(BufReader::new(f)).map_err(|e| e.to_string())?;
    for i in 0..z.len() {
        let mut e = z.by_index(i).map_err(|e| e.to_string())?;
        let name = e.name().map_err(|e| e.to_string())?.to_string();
        let Some(path) = e.enclosed_name() else {
            return Err(format!("{name} 出了目录"));
        };
        let Some(rel) = stripped(&path, strip)? else {
            continue;
        };
        let dst = place(into, &rel)?;
        if e.is_dir() {
            fs::create_dir_all(&dst).map_err(|err| format!("{name}：{err}"))?;
            continue;
        }
        if fs::symlink_metadata(&dst).is_ok_and(|m| !m.is_dir()) {
            let _ = fs::remove_file(&dst);
        }
        if e.is_symlink() {
            let mut target = String::new();
            e.read_to_string(&mut target)
                .map_err(|err| format!("{name}：{err}"))?;
            std::os::unix::fs::symlink(&target, &dst).map_err(|err| format!("{name}：{err}"))?;
            continue;
        }
        let mut out = fs::File::create(&dst).map_err(|err| format!("{name}：{err}"))?;
        io::copy(&mut e, &mut out).map_err(|err| format!("{name}：{err}"))?;
        if let Some(mode) = e.unix_mode() {
            fs::set_permissions(&dst, fs::Permissions::from_mode(mode & 0o777))
                .map_err(|err| format!("{name}：{err}"))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{self, Item, Server};
    use std::os::unix::fs::PermissionsExt;

    struct Tmp(PathBuf);
    impl Tmp {
        fn new(tag: &str) -> Tmp {
            static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let p = std::env::temp_dir().join(format!(
                "dsf-{tag}-{}-{}",
                std::process::id(),
                N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            ));
            let _ = fs::remove_dir_all(&p);
            fs::create_dir_all(&p).unwrap();
            Tmp(p)
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn mode(p: &Path) -> u32 {
        fs::metadata(p).unwrap().permissions().mode() & 0o777
    }

    fn arch(url: String, body: &[u8], strip: u32) -> Archive {
        Archive {
            url,
            sha256: fixtures::sha256(body),
            strip,
        }
    }

    const TOOL: &[u8] = b"#!/bin/sh\necho t\n";

    fn items() -> Vec<Item<'static>> {
        vec![
            Item::File("top/bin/tool", 0o755, TOOL),
            Item::File("top/share/note", 0o644, b"n\n"),
            Item::Link("top/bin/alias", "tool"),
        ]
    }

    /// tar.gz · tar.xz · zip 经回环 HTTP 下、核、解：strip 0 与 1，可执行位与符号链接照原样。
    #[test]
    fn each_kind_downloads_verifies_and_unpacks_with_strip() {
        let t = Tmp::new("kinds");
        let tgz = fixtures::tar_gz(&items());
        let txz = fixtures::tar_xz(&items());
        let zip = fixtures::zip(&items());
        let srv = Server::start(&[
            ("a.tar.gz", tgz.clone()),
            ("a.tgz", tgz.clone()),
            ("a.tar.xz", txz.clone()),
            ("a.zip", zip.clone()),
        ]);
        for (name, body) in [
            ("a.tar.gz", &tgz),
            ("a.tgz", &tgz),
            ("a.tar.xz", &txz),
            ("a.zip", &zip),
        ] {
            for strip in [0u32, 1] {
                let a = arch(srv.url(name), body, strip);
                let dir = t.0.join(format!("{name}-{strip}"));
                fetch_into(&[a], &dir).unwrap_or_else(|e| panic!("{name} strip={strip}：{e}"));
                let base = if strip == 0 {
                    dir.join("top")
                } else {
                    dir.clone()
                };
                assert_eq!(fs::read(base.join("bin/tool")).unwrap(), TOOL, "{name}");
                assert_eq!(mode(&base.join("bin/tool")), 0o755, "{name} 可执行位留着");
                assert_eq!(mode(&base.join("share/note")), 0o644, "{name}");
                assert_eq!(
                    fs::read_link(base.join("bin/alias")).unwrap(),
                    Path::new("tool"),
                    "{name} 符号链接照原样"
                );
                assert!(!dir.join(".devsched-dl").exists(), "{name} 临时文件删了");
                if strip == 1 {
                    assert!(!dir.join("top").exists());
                }
            }
        }
    }

    #[test]
    fn hard_links_in_a_tar_follow_the_same_strip() {
        let t = Tmp::new("hard");
        let body = fixtures::tar_gz(&[
            Item::File("top/a", 0o755, b"x"),
            Item::Hard("top/b", "top/a"),
        ]);
        let f = t.0.join("h.tar.gz");
        fs::write(&f, &body).unwrap();
        let dir = t.0.join("d");
        fetch_into(&[arch(format!("file://{}", f.display()), &body, 1)], &dir).unwrap();
        assert_eq!(fs::read(dir.join("b")).unwrap(), b"x");
    }

    #[test]
    fn several_archives_merge_into_one_dir() {
        let t = Tmp::new("merge");
        let zip = fixtures::zip(&[Item::File("top/bin/z", 0o755, b"z")]);
        let tgz = fixtures::tar_gz(&[Item::File("lib/l", 0o644, b"l")]);
        let srv = Server::start(&[("z.zip", zip.clone()), ("l.tar.gz", tgz.clone())]);
        let dir = t.0.join("d");
        fetch_into(
            &[
                arch(srv.url("z.zip"), &zip, 1),
                arch(srv.url("l.tar.gz"), &tgz, 0),
            ],
            &dir,
        )
        .unwrap();
        assert!(dir.join("bin/z").is_file() && dir.join("lib/l").is_file());
    }

    #[test]
    fn wrong_sha256_names_the_url_and_leaves_nothing() {
        let t = Tmp::new("sha");
        let tgz = fixtures::tar_gz(&items());
        let srv = Server::start(&[("a.tar.gz", tgz)]);
        let url = srv.url("a.tar.gz");
        let dir = t.0.join("d");
        let e = fetch_into(
            &[Archive {
                url: url.clone(),
                sha256: "0".repeat(64),
                strip: 0,
            }],
            &dir,
        )
        .unwrap_err();
        assert!(e.contains("sha256 不对") && e.contains(&url), "{e}");
        assert!(!dir.exists(), "错了整个目录删掉");
    }

    /// 盘上那份跟流过的字节不一样（NFS 家目录配额满时，写进去的错要到落盘才报）⇒ 照 sha256 不对报、删掉，不拿去解。
    #[test]
    fn bytes_on_disk_that_differ_from_the_stream_are_refused() {
        let t = Tmp::new("disk");
        let body = fixtures::tar_xz(&items());
        let src = t.0.join("a.tar.xz");
        fs::write(&src, &body).unwrap();
        let a = arch(format!("file://{}", src.display()), &body, 0);
        let dest = t.0.join("dl");
        fn flip(p: &Path) {
            let mut b = fs::read(p).unwrap();
            let n = b.len() / 2;
            b[n] ^= 0xff;
            fs::write(p, b).unwrap();
        }
        AFTER_WRITE.with(|c| c.set(Some(flip)));
        let r = download(&a, &dest);
        AFTER_WRITE.with(|c| c.set(None));
        let e = r.expect_err("盘上那份残了还当下成了");
        assert!(e.contains("sha256 不对") && e.contains(&a.url), "{e}");
        assert!(!dest.exists(), "残的那份删了");
    }

    #[test]
    fn missing_url_says_which_and_why() {
        let t = Tmp::new("404");
        let srv = Server::start(&[]);
        let url = srv.url("nope.tar.gz");
        let e = fetch_into(
            &[Archive {
                url: url.clone(),
                sha256: "0".repeat(64),
                strip: 0,
            }],
            &t.0.join("d"),
        )
        .unwrap_err();
        assert!(
            e.starts_with("下不来") && e.contains(&url) && e.contains("404"),
            "{e}"
        );
        let gone = format!("file://{}", t.0.join("nope.zip").display());
        let e = download(
            &Archive {
                url: gone.clone(),
                sha256: "0".repeat(64),
                strip: 0,
            },
            &t.0.join("x"),
        )
        .unwrap_err();
        assert!(
            e.contains(&gone) && e.len() > gone.len() + 12,
            "整句原因：{e}"
        );
    }

    #[test]
    fn a_broken_archive_names_the_url() {
        let t = Tmp::new("broken");
        for name in ["b.tar.gz", "b.tar.xz", "b.zip"] {
            let body = b"not an archive at all".to_vec();
            let f = t.0.join(name);
            fs::write(&f, &body).unwrap();
            let url = format!("file://{}", f.display());
            let e = fetch_into(&[arch(url.clone(), &body, 0)], &t.0.join("d")).unwrap_err();
            assert!(e.starts_with("解不开") && e.contains(&url), "{name}：{e}");
            assert!(!t.0.join("d").exists());
        }
    }

    #[test]
    fn names_out_of_the_dir_are_refused() {
        let t = Tmp::new("escape");
        // 经档里的符号链接写出去（指向的是这个临时目录里、解包目录外的一处）
        let outside = t.0.join("outside");
        fs::create_dir_all(&outside).unwrap();
        let target = outside.display().to_string();
        let body = fixtures::tar_gz(&[
            Item::Link("top/out", &target),
            Item::File("top/out/escaped", 0o644, b"x"),
        ]);
        let f = t.0.join("e.tar.gz");
        fs::write(&f, &body).unwrap();
        let e = fetch_into(
            &[arch(format!("file://{}", f.display()), &body, 1)],
            &t.0.join("d"),
        )
        .unwrap_err();
        assert!(!outside.join("escaped").exists(), "没写出去");
        assert!(e.contains("出了目录"), "{e}");
        assert!(stripped(Path::new("a/../../b"), 0).is_err());
        assert!(stripped(Path::new("/abs"), 0).is_err());
        assert_eq!(stripped(Path::new("a"), 1).unwrap(), None, "层数不够的跳过");
    }

    /// 硬链接借档里的符号链接指到目录外 ⇒ 拒；目录项撞上同名的、指到外面的符号链接 ⇒ 不顺着它改外面。
    #[test]
    fn hard_links_and_dirs_do_not_reach_out_through_links() {
        let t = Tmp::new("reach");
        let outside = t.0.join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("secret"), b"s").unwrap();
        fs::set_permissions(&outside, fs::Permissions::from_mode(0o700)).unwrap();
        let target = outside.display().to_string();
        let hard = fixtures::tar_gz(&[
            Item::Link("top/out", &target),
            Item::Hard("top/copy", "top/out/secret"),
        ]);
        let f = t.0.join("h.tar.gz");
        fs::write(&f, &hard).unwrap();
        let d = t.0.join("d");
        let e = fetch_into(&[arch(format!("file://{}", f.display()), &hard, 1)], &d).unwrap_err();
        assert!(e.contains("出了目录"), "{e}");
        // 目录项：先是指到外面的符号链接，再来一个同名目录（0o777）
        let mut b = tar::Builder::new(Vec::new());
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(tar::EntryType::Symlink);
        h.set_size(0);
        b.append_link(&mut h, "top/x", &target).unwrap();
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(tar::EntryType::Directory);
        h.set_size(0);
        h.set_mode(0o777);
        b.append_data(&mut h, "top/x", &[][..]).unwrap();
        let raw = b.into_inner().unwrap();
        let gz = {
            let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            e.write_all(&raw).unwrap();
            e.finish().unwrap()
        };
        let f = t.0.join("x.tar.gz");
        fs::write(&f, &gz).unwrap();
        fetch_into(&[arch(format!("file://{}", f.display()), &gz, 1)], &d).unwrap();
        assert_eq!(mode(&outside), 0o700, "外面那个目录的权限没被改");
        assert!(d.join("x").is_dir() && !d.join("x").is_symlink());
    }

    /// tar.xz 里 tar 那一步错了 ⇒ 报的是 tar 那一步的原因，不是「管道断了」；顶层够不上 strip 的项跳过。
    #[test]
    fn xz_reports_the_tar_reason_and_strip_skips_shallow_items() {
        let t = Tmp::new("xz");
        let outside = t.0.join("outside");
        fs::create_dir_all(&outside).unwrap();
        let target = outside.display().to_string();
        let big = vec![b'x'; 1 << 20];
        let body = fixtures::tar_xz(&[
            Item::Link("top/out", &target),
            Item::File("top/out/escaped", 0o644, b"x"),
            Item::File("top/after", 0o644, &big),
        ]);
        let f = t.0.join("e.tar.xz");
        fs::write(&f, &body).unwrap();
        let e = fetch_into(
            &[arch(format!("file://{}", f.display()), &body, 1)],
            &t.0.join("d"),
        )
        .unwrap_err();
        assert!(e.contains("出了目录") && !e.contains("：xz："), "{e}");
        let body = fixtures::tar_xz(&[
            Item::File("README", 0o644, b"r"),
            Item::File("top/a", 0o644, b"a"),
        ]);
        let f = t.0.join("s.tar.xz");
        fs::write(&f, &body).unwrap();
        let d = t.0.join("s");
        fetch_into(&[arch(format!("file://{}", f.display()), &body, 1)], &d).unwrap();
        assert!(d.join("a").is_file() && !d.join("README").exists());
    }

    #[test]
    fn conda_unpacks_pkg_and_info_apart() {
        let t = Tmp::new("conda");
        let body = fixtures::conda(
            "q-1",
            &[Item::File("bin/q", 0o755, b"q")],
            &[Item::File("info/has_prefix", 0o644, b"/ph text bin/q\n")],
        );
        let f = t.0.join("q-1.conda");
        fs::write(&f, &body).unwrap();
        let a = arch(format!("file://{}", f.display()), &body, 0);
        let (pkg, info) = (t.0.join("p"), t.0.join("i"));
        fs::create_dir_all(&pkg).unwrap();
        fs::create_dir_all(&info).unwrap();
        unpack_conda(&a, &f, &pkg, &info).unwrap();
        assert_eq!(mode(&pkg.join("bin/q")), 0o755);
        assert!(info.join("info/has_prefix").is_file());
        assert!(!pkg.join("info").exists());
    }

    /// `.conda` 也由 `fetch_into` 收：占位前缀换成这一项的目录（照 conda 的样子取长）；文本照换，
    /// 二进制在原字符串里换、补 NUL 保长度；info 不进这一项的目录。
    #[test]
    fn conda_is_fetched_and_relocated_into_its_dir() {
        let t = Tmp::new("conda-into");
        let ph = format!("/build/feedstock/_h_env{}", "_placehold".repeat(20));
        let mut bin = b"\x7fELF\0".to_vec();
        bin.extend_from_slice(format!("{ph}/share/v\0tail").as_bytes());
        let text = format!("prefix={ph}/lib\n");
        let hp = format!("{ph} binary bin/qzt\n{ph} text etc/qzt.conf\n");
        let body = fixtures::conda(
            "t-1",
            &[
                Item::File("bin/qzt", 0o755, &bin),
                Item::File("etc/qzt.conf", 0o644, text.as_bytes()),
            ],
            &[Item::File("info/has_prefix", 0o644, hp.as_bytes())],
        );
        let f = t.0.join("t-1.conda");
        fs::write(&f, &body).unwrap();
        let a = arch(format!("file://{}", f.display()), &body, 0);
        let dir = t.0.join("env/t-0123");
        fetch_into(&[a], &dir).unwrap();
        let p = dir.display().to_string();
        let got = fs::read(dir.join("bin/qzt")).unwrap();
        assert_eq!(got.len(), bin.len(), "二进制保长度");
        assert!(
            got.starts_with(format!("\x7fELF\0{p}/share/v\0").as_bytes()),
            "{got:?}"
        );
        assert!(got.ends_with(b"\0tail"));
        assert_eq!(
            fs::read_to_string(dir.join("etc/qzt.conf")).unwrap(),
            format!("prefix={p}/lib\n")
        );
        assert_eq!(mode(&dir.join("bin/qzt")), 0o755);
        let names: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(
            !names
                .iter()
                .any(|n| n == "info" || n.starts_with(".devsched")),
            "info 与临时的不留在这一项的目录：{names:?}"
        );
    }

    #[test]
    fn relocate_binary_keeps_length_and_text_just_replaces() {
        let ph = b"/build/_h_env_placehold_placehold";
        let mut data = b"head\0".to_vec();
        data.extend_from_slice(ph);
        data.extend_from_slice(b"/share/terminfo\0tail");
        let out = relocate(&data, ph, b"/r/t", true).unwrap();
        assert_eq!(out.len(), data.len());
        let s = String::from_utf8_lossy(&out);
        assert!(s.starts_with("head\0/r/t/share/terminfo\0"), "{s:?}");
        assert!(s.ends_with("\0tail"));
        assert!(relocate(&data, ph, &vec![b'x'; ph.len() + 1], true).is_err());
        let txt = relocate(
            b"prefix=/build/_h_env_placehold_placehold/lib\n",
            ph,
            b"/r/t",
            false,
        )
        .unwrap();
        assert_eq!(txt, b"prefix=/r/t/lib\n");
    }

    /// 调度端经连接送来的字节（一截一截从通道来，空的一截 ＝ 这一份完了）照自己下的同一条路核 · 解；
    /// 送的那头半路说送不成 ⇒ 回那一句、目录不留。
    #[test]
    fn fed_bytes_go_the_same_way_as_downloaded_ones() {
        let t = Tmp::new("fed");
        let tgz = fixtures::tar_gz(&items());
        let zip = fixtures::zip(&[Item::File("z/lib/l", 0o644, b"l\n")]);
        let a = arch("https://h/a.tar.gz".into(), &tgz, 1);
        let b = arch("https://h/b.zip".into(), &zip, 1);
        let (tx, rx) = std::sync::mpsc::channel();
        for body in [&tgz, &zip] {
            for c in body.chunks(7) {
                tx.send(Ok(c.to_vec())).unwrap();
            }
            tx.send(Ok(Vec::new())).unwrap();
        }
        let dir = t.0.join("d");
        fetch_into_with(&[a.clone(), b], &dir, |_| Ok(Box::new(Fed::new(&rx)))).unwrap();
        assert_eq!(fs::read(dir.join("bin/tool")).unwrap(), TOOL);
        assert!(dir.join("lib/l").is_file());
        // 送的那头送不成
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(Ok(tgz[..10].to_vec())).unwrap();
        tx.send(Err("本机也下不来 https://h/a.tar.gz：断网".into()))
            .unwrap();
        let e = fetch_into_with(std::slice::from_ref(&a), &dir, |_| {
            Ok(Box::new(Fed::new(&rx)))
        })
        .unwrap_err();
        assert!(e.contains("本机也下不来") && e.contains(&a.url), "{e}");
        assert!(!dir.exists(), "错了整个目录删掉");
        // 连接断了（发的那头没了）也算没送完
        let (tx, rx) = std::sync::mpsc::channel::<Result<Vec<u8>, String>>();
        tx.send(Ok(tgz[..10].to_vec())).unwrap();
        drop(tx);
        let e = fetch_into_with(&[a], &dir, |_| Ok(Box::new(Fed::new(&rx)))).unwrap_err();
        assert!(e.contains("没送完"), "{e}");
    }

    #[test]
    fn kinds_by_suffix() {
        assert_eq!(kind("x.conda"), Some(Kind::Conda));
        assert_eq!(kind("x.tgz"), Some(Kind::TarGz));
        assert_eq!(kind("x.tar.xz"), Some(Kind::TarXz));
        assert_eq!(kind("x.zip"), Some(Kind::Zip));
        assert_eq!(kind("x.tar.bz2"), None);
    }
}
