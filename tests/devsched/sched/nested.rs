//! 端到端：真 `devsched` 程序，只有本机一行的主机表。分段派的入口被套进一趟作业里（`devsched -- … devsched --segs <清单>`）
//! ⇒ 里层当场退 2、说别套，清单里的段一个都不起（不原地挤在外层那一个位里跑，也不占着位再排队）。
//! 配置 · 状态目录 · 树 · 家目录都在私有临时目录里；不连远端。

use std::path::{Path, PathBuf};
use std::process::Command;

const DEVSCHED: &str = env!("CARGO_BIN_EXE_devsched");

struct Tmp(PathBuf);

impl Tmp {
    fn new(tag: &str) -> Tmp {
        let p = std::env::temp_dir().join(format!("devsched-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Tmp(p)
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write(p: &Path, text: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

#[test]
fn segs_inside_a_job_is_refused_and_no_segment_runs() {
    let t = Tmp::new("nested");
    let d = &t.0;
    write(&d.join("cfg/hosts"), "here 2 local\n");
    write(
        &d.join("cfg/projects/p.conf"),
        "marker = m\nreq = local -- *\n",
    );
    write(&d.join("tree/m"), "m");
    std::fs::create_dir_all(d.join("home")).unwrap();
    let ran = d.join("ran");
    write(
        &d.join("list"),
        &format!("a local -- touch {}\n", ran.display()),
    );
    let bin = Path::new(DEVSCHED).parent().unwrap();
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let cfg = d.join("cfg");
    let inner = format!(
        "devsched --config {} --segs {}",
        cfg.display(),
        d.join("list").display()
    );
    let out = Command::new(DEVSCHED)
        .arg("--config")
        .arg(&cfg)
        .args(["--", "sh", "-c", &inner])
        .current_dir(d.join("tree"))
        .env("PATH", &path)
        .env("HOME", d.join("home"))
        .env("DEVSCHED_STATE", d.join("st"))
        .env_remove("DEVSCHED_JOB")
        .env_remove("DEVSCHED_SEG")
        .env_remove("DEVSCHED_LOCAL")
        .env_remove("DEVSCHED_PRIO")
        .output()
        .unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!ran.exists(), "套在一趟作业里的分段派把段原地跑了：{said}");
    assert_eq!(out.status.code(), Some(2), "{said}");
    let last = String::from_utf8_lossy(&out.stderr)
        .lines()
        .rfind(|l| l.starts_with("[devsched] "))
        .unwrap_or_default()
        .to_string();
    assert!(
        last.contains("别套 `devsched --`"),
        "末行没说清怎么敲：{said}"
    );
}
