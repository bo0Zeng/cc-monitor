//! 开发机写盘预算：本机今天往 `/` 所在那块盘写了多少（主机表本机那一行 `write_budget`，见 CONFIG.md）。
//! 读 `/proc/diskstats` 那块盘的写入扇区，减去状态目录 `wbudget` 记的当天起点；只读，不起进程。

use std::fs;
use std::path::Path;

/// 一个扇区（`/proc/diskstats` 的单位，与盘的物理扇区无关）。
const SECTOR: u64 = 512;

/// `/proc/diskstats` 里那块盘写过的扇区数（第 10 列）。
pub fn sectors_written(diskstats: &str, disk: &str) -> Option<u64> {
    diskstats.lines().find_map(|l| {
        let f: Vec<&str> = l.split_whitespace().collect();
        (f.get(2) == Some(&disk))
            .then(|| f.get(9)?.parse().ok())
            .flatten()
    })
}

/// `/sys/dev/block/<主>:<次>` 那一项（已解开链接）是哪块整盘：分区（带 `partition` 文件）⇒ 它的上一层。
pub fn whole_disk(dev_dir: &Path) -> Option<String> {
    let d = fs::canonicalize(dev_dir).ok()?;
    let disk = if d.join("partition").exists() {
        d.parent()?.to_path_buf()
    } else {
        d
    };
    Some(disk.file_name()?.to_string_lossy().into_owned())
}

/// 当天起点：`<本地日期> <boot_id> <扇区>`。日期或 boot_id 跟此刻的不同（换了一天 · 重启过）⇒ 作废。
pub fn since_mark(mark: Option<&str>, day: &str, boot: &str, now: u64) -> (u64, Option<String>) {
    let start = mark.and_then(|m| {
        let f: Vec<&str> = m.split_whitespace().collect();
        (f.len() == 3 && f[0] == day && f[1] == boot)
            .then(|| f[2].parse::<u64>().ok())
            .flatten()
    });
    match start {
        Some(s) if s <= now => ((now - s) * SECTOR, None),
        _ => (0, Some(format!("{day} {boot} {now}\n"))),
    }
}

/// 本地日期 `YYYY-MM-DD`。
fn local_day() -> Option<String> {
    let t = unsafe { libc::time(std::ptr::null_mut()) };
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: localtime_r 只写我们给的结构
    if unsafe { libc::localtime_r(&t, &mut tm) }.is_null() {
        return None;
    }
    Some(format!(
        "{:04}-{:02}-{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday
    ))
}

/// 「今天」：本地日期与 boot_id（跟 `wbudget` 起点同一个今天：换了一天 · 重启过就是新的一天）。
fn today() -> Option<(String, String)> {
    let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
    Some((local_day()?, boot.trim().to_string()))
}

/// 本机那一支跑完一趟：记下它往盘上写了多少（状态目录 `wbudget.jobs`，一趟一行 `<日期> <boot_id> <项目> <字节>`）。
/// 文件里有不是今天的行 ⇒ 这一回整份重写、只留今天的。
pub fn record_job(state_dir: &Path, project: &str, bytes: u64) -> std::io::Result<()> {
    use std::io::Write;
    let Some((day, boot)) = today() else {
        return Ok(());
    };
    let p = state_dir.join("wbudget.jobs");
    let project = if project.is_empty() || project.contains(char::is_whitespace) {
        "?"
    } else {
        project
    };
    let line = format!("{day} {boot} {project} {bytes}\n");
    let old = fs::read_to_string(&p).unwrap_or_default();
    let mine = |l: &str| {
        let mut f = l.split_whitespace();
        f.next() == Some(day.as_str()) && f.next() == Some(boot.as_str())
    };
    if old.lines().all(mine) {
        return fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&p)?
            .write_all(line.as_bytes());
    }
    // 换了一天：整份换成今天的（写临时一份再改名：别的进程这一刻读到的是旧的或新的整份，不是截断了的空文件）
    let kept: String = old
        .lines()
        .filter(|l| mine(l))
        .map(|l| format!("{l}\n"))
        .collect();
    let tmp = p.with_extension(format!("tmp{}", std::process::id()));
    fs::write(&tmp, kept + &line)?;
    fs::rename(&tmp, &p)
}

/// 今天各项目合计写了多少字节（照 `wbudget.jobs` 里今天的行）。
pub fn jobs_today(state_dir: &Path) -> std::collections::BTreeMap<String, u64> {
    let mut m = std::collections::BTreeMap::new();
    let Some((day, boot)) = today() else {
        return m;
    };
    for l in fs::read_to_string(state_dir.join("wbudget.jobs"))
        .unwrap_or_default()
        .lines()
    {
        let f: Vec<&str> = l.split_whitespace().collect();
        if let [d, b, p, n] = f[..] {
            if d == day && b == boot {
                *m.entry(p.to_string()).or_insert(0) += n.parse::<u64>().unwrap_or(0);
            }
        }
    }
    m
}

/// 本进程收过的子进程（连它们收过的子孙）交给块设备的写，字节（`getrusage(RUSAGE_CHILDREN)` 的 `ru_oublock` × 512）。
/// 内存盘上的写不算。
pub fn children_written() -> Option<u64> {
    let mut r: libc::rusage = unsafe { std::mem::zeroed() };
    // SAFETY: getrusage 只写我们给的结构
    if unsafe { libc::getrusage(libc::RUSAGE_CHILDREN, &mut r) } != 0 {
        return None;
    }
    Some(r.ru_oublock as u64 * SECTOR)
}

/// 本机今天写了多少字节；认不出盘 · 读不到 ⇒ None。头一回量（或换了一天 · 重启过）就记下起点、当 0。
pub fn written_today(state_dir: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    let dev = fs::metadata("/").ok()?.dev();
    let (maj, min) = (libc::major(dev), libc::minor(dev));
    let disk = whole_disk(Path::new(&format!("/sys/dev/block/{maj}:{min}")))?;
    let now = sectors_written(&fs::read_to_string("/proc/diskstats").ok()?, &disk)?;
    let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
    let p = state_dir.join("wbudget");
    let mark = fs::read_to_string(&p).ok();
    let (bytes, new_mark) = since_mark(mark.as_deref(), &local_day()?, boot.trim(), now);
    if let Some(m) = new_mark {
        fs::write(&p, m).ok()?;
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 一趟一行记今天的；有不是今天的行 ⇒ 下一回写时清掉，合计不算它。
    #[test]
    fn job_writes_add_up_per_project_and_old_days_drop_out() {
        let t = crate::testkit::TempDir::new("wbjobs");
        std::fs::write(t.path().join("wbudget.jobs"), "2000-01-01 b0 alpha 999\n").unwrap();
        record_job(t.path(), "alpha", 5).unwrap();
        record_job(t.path(), "alpha", 7).unwrap();
        record_job(t.path(), "beta", 1).unwrap();
        let m = jobs_today(t.path());
        assert_eq!(m.get("alpha"), Some(&12));
        assert_eq!(m.get("beta"), Some(&1));
        let body = std::fs::read_to_string(t.path().join("wbudget.jobs")).unwrap();
        assert!(!body.contains("2000-01-01"), "{body}");
    }

    #[test]
    fn reads_the_written_sectors_of_that_disk() {
        let s = " 259       0 nvme0n1 648 207 3260 1511 527 415 8979 1631 0 382\n \
                 259       2 nvme0n1p2 6 2 3 1 5 4 77 1 0 4\n";
        assert_eq!(sectors_written(s, "nvme0n1"), Some(8979));
        assert_eq!(sectors_written(s, "nvme0n1p2"), Some(77));
        assert_eq!(sectors_written(s, "sda"), None);
    }

    #[test]
    fn a_partition_resolves_to_its_disk() {
        let t = crate::testkit::TempDir::new("wbudget");
        let disk = t.path().join("block/sdz");
        std::fs::create_dir_all(disk.join("sdz1")).unwrap();
        std::fs::write(disk.join("sdz1/partition"), "1").unwrap();
        assert_eq!(whole_disk(&disk.join("sdz1")).as_deref(), Some("sdz"));
        assert_eq!(whole_disk(&disk).as_deref(), Some("sdz"));
        assert_eq!(whole_disk(&t.path().join("nope")), None);
    }

    #[test]
    fn the_start_mark_resets_on_a_new_day_or_boot() {
        assert_eq!(
            since_mark(None, "2026-11-16", "b1", 100),
            (0, Some("2026-11-16 b1 100\n".into()))
        );
        let m = "2026-11-16 b1 100\n";
        assert_eq!(
            since_mark(Some(m), "2026-11-16", "b1", 300),
            (200 * 512, None)
        );
        assert_eq!(
            since_mark(Some(m), "2026-11-17", "b1", 300),
            (0, Some("2026-11-17 b1 300\n".into())),
            "换了一天"
        );
        assert_eq!(
            since_mark(Some(m), "2026-11-16", "b2", 30),
            (0, Some("2026-11-16 b2 30\n".into())),
            "重启过"
        );
        assert_eq!(
            since_mark(Some("坏的"), "2026-11-16", "b1", 30)
                .1
                .as_deref(),
            Some("2026-11-16 b1 30\n")
        );
    }
}
