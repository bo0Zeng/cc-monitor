//! 随节点常驻的服务：作业帧的 `services` 给出（节点不认是什么程序），按键去重，只主节点起；
//! 不进任何作业组、不带任何一趟的记号（作业收尾 · 停作业扫不到它），软限压到线、算进「我们的」；
//! 撞内存或压力停线时连它一起停、下一趟带它的作业再起；节点退出时停掉。

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::process::Stdio;

use crate::procs;
use crate::root::Root;
use devsched_wire as wire;

/// `state/jobs/` 下服务那一份记录的名字头（作业的记录是 4 位短号，撞不上）。
pub const RECORD_PREFIX: &str = "svc-";

#[derive(Debug, Clone)]
pub struct Running {
    pub pid: i32,
    /// 套接字变量与那条路径（见 [`sock_path`]）
    pub sock: Option<(String, PathBuf)>,
}

/// 起着的服务（键 → 那一份）。
#[derive(Debug, Default)]
pub struct Services {
    pub running: BTreeMap<String, Running>,
    /// 上次起没成的键（只记头一回）
    pub failing: std::collections::BTreeSet<String>,
}

/// 这份服务的套接字：`<根>/state/jobs-<构建>/svc-<键>.sock`（根与 `state/` 只给自己，同机别的账号进不来；不开 TCP 端口；
/// 带构建：新旧两份节点程序各起各的服务，不互删）。
/// 路径超了 108 字节 ⇒ 起不了；上回留下的那份文件先删掉（不然服务绑不上）。
fn sock_path(root: &Root, key: &str) -> std::io::Result<PathBuf> {
    let p = sock_file(root, key);
    if !crate::root::unix_path_ok(&p) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("套接字路径 {} 超过 108 字节", p.display()),
        ));
    }
    match fs::remove_file(&p) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    Ok(p)
}

/// 服务起不来时给作业的套接字变量：就是 [`sock_path`] 那一条（不删已有的文件），客户端连不到服务会在它上面自己起一份，
/// 不退回人人连得上的回环 TCP 端口。没写 `sock` · 路径过 108 字节 · 键不合 ⇒ None。
pub fn sock_for(root: &Root, s: &wire::Service) -> Option<(String, PathBuf)> {
    let var = s.sock.as_ref()?;
    if !key_ok(&s.key) {
        return None;
    }
    let p = sock_file(root, &s.key);
    crate::root::unix_path_ok(&p).then(|| (var.clone(), p))
}

/// 这份服务的套接字文件（只算路径）：起服务 · 起不来时给作业都是它。
fn sock_file(root: &Root, key: &str) -> PathBuf {
    root.jobs_dir().join(format!("{RECORD_PREFIX}{key}.sock"))
}

/// 键只许字母数字（它要进记录的文件名）。
pub fn key_ok(k: &str) -> bool {
    !k.is_empty() && k.len() <= 64 && k.chars().all(|c| c.is_ascii_alphanumeric())
}

/// 起一份：环境清空后只放 HOME（节点自己的）· PATH（服务的段 ＋ 节点的 PATH）· 帧里给的变量 · 套接字变量；
/// 前台起（新会话、父进程死亡信号），记进 `state/jobs/svc-<键>`（起来清残留照它停掉上次的）。
pub fn start(root: &Root, s: &wire::Service, nproc_soft: u64) -> std::io::Result<Running> {
    if !key_ok(&s.key) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("服务的键「{}」只能包含字母和数字", s.key),
        ));
    }
    let mut env: Vec<(OsString, OsString)> = Vec::new();
    if let Some(h) = std::env::var_os("HOME") {
        env.push(("HOME".into(), h));
    }
    env.push(("PATH".into(), root.job_path(&s.path, None)));
    env.extend(s.env.iter().map(|(k, v)| (k.into(), v.into())));
    let sock = match &s.sock {
        Some(var) => {
            let p = sock_path(root, &s.key)?;
            env.push((var.into(), p.clone().into()));
            Some((var.clone(), p))
        }
        None => None,
    };
    let out = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(root.log().join(format!("{RECORD_PREFIX}{}.log", s.key)));
    let (o, e) = match out {
        Ok(f) => (Stdio::from(f.try_clone()?), Stdio::from(f)),
        Err(_) => (Stdio::null(), Stdio::null()),
    };
    let argv = [OsString::from("sh"), "-c".into(), (&s.cmd).into()];
    let pid = procs::spawn_detached(&argv, &env, Some(nproc_soft), o, e)?;
    let _ = procs::write_record(
        &root.jobs_dir(),
        &format!("{RECORD_PREFIX}{}", s.key),
        pid,
        std::ffi::OsStr::new(""),
    );
    Ok(Running { pid, sock })
}

impl Services {
    pub fn pids(&self) -> impl Iterator<Item = i32> + '_ {
        self.running.values().map(|r| r.pid)
    }

    /// 停掉这一份（整组：它起的子进程也在组里）、删记录。只发信号；回收归调用方的 reap。
    pub fn stop(&mut self, root: &Root, key: &str) -> Option<Running> {
        let r = self.running.remove(key)?;
        procs::kill_group(r.pid, None, 0);
        procs::remove_record(&root.jobs_dir(), &format!("{RECORD_PREFIX}{key}"));
        Some(r)
    }

    /// 全停，返回停了的（键, 进程号）。
    pub fn stop_all(&mut self, root: &Root) -> Vec<(String, i32)> {
        let keys: Vec<String> = self.running.keys().cloned().collect();
        keys.into_iter()
            .filter_map(|k| self.stop(root, &k).map(|r| (k, r.pid)))
            .collect()
    }

    /// 那个进程号是哪一份服务的键。
    pub fn key_of(&self, pid: i32) -> Option<String> {
        self.running
            .iter()
            .find(|(_, r)| r.pid == pid)
            .map(|(k, _)| k.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::root::testdir::TestDir;

    fn svc(key: &str) -> wire::Service {
        wire::Service {
            key: key.into(),
            cmd: "true".into(),
            env: Default::default(),
            path: vec![],
            sock: Some("QS_SOCK".into()),
        }
    }

    /// 起不来那一支给作业的套接字变量：就是起服务那一条路径、不删已有的文件；路径过长 ⇒ 没有。
    #[test]
    fn the_fallback_socket_is_the_services_own_path() {
        let d = TestDir::new("svcsock");
        let r = Root::new(d.0.join("r"));
        r.ensure().unwrap();
        let (var, p) = sock_for(&r, &svc("qz")).unwrap();
        assert_eq!(var, "QS_SOCK");
        assert_eq!(p, sock_path(&r, "qz").unwrap());
        fs::write(&p, "").unwrap();
        assert_eq!(sock_for(&r, &svc("qz")).unwrap().1, p);
        assert!(p.exists(), "不删已有的那份");
        assert!(sock_for(&r, &svc(&"k".repeat(64))).is_none(), "过 108 字节");
        let mut none = svc("qz");
        none.sock = None;
        assert!(sock_for(&r, &none).is_none(), "没写 sock ⇒ 没有");
    }
}
