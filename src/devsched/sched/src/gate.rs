//! 门槛：派之前照主机表的放行线拿资源事实判；判不了当不放行。跑着什么时候停 · 退 · 清是主机表 `on=` 的收场触发（`Host::on`）。
//! 主机表的单位：mem · tmp · disk 是 G（GiB），psi · iopsi 是百分数，threads 是个数；帧里 mem · tmp · disk 是 MiB。

use crate::config::Host;
use devsched_wire::Facts;
use life_core::probe;

const MIB_PER_G: f64 = 1024.0;

/// 主机表没写时也给用户留的余量（G）：内存与盘不写也不能被作业吃满。
const DEFAULT_KEEP: &[(&str, f64)] = &[("keep_mem", 2.0), ("keep_disk", 10.0)];

/// 一趟申请的核 · 内存 · 盘（也用来记一台上我们已申请的合计）。
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Want {
    pub cpus: u32,
    /// G
    pub mem: f64,
    /// G
    pub disk: f64,
    /// 记的线程：同类实测的峰值（申请里没有线程；没实测 ⇒ 0），给主机表 `threads` 门槛算
    pub threads: u32,
}

impl Want {
    pub fn of(plan: &crate::plan::Plan) -> Want {
        Want {
            cpus: plan.cpus,
            mem: plan.mem,
            disk: plan.disk,
            threads: 0,
        }
    }
    pub fn plus(self, o: Want) -> Want {
        Want {
            cpus: self.cpus + o.cpus,
            mem: self.mem + o.mem,
            disk: self.disk + o.disk,
            threads: self.threads + o.threads,
        }
    }
}

/// 没放行：机器那一层（压力 · 线程 · /tmp · 量不到）还是这一趟装不下（核 · 内存 · 盘）。前者冷那台，后者不冷。
#[derive(Debug, Clone, PartialEq)]
pub enum Deny {
    Machine(String),
    Fit(String),
}

impl Deny {
    pub fn why(&self) -> &str {
        match self {
            Deny::Machine(w) | Deny::Fit(w) => w,
        }
    }
}

/// G 数照写法印：整数不带小数。
pub fn g(x: f64) -> String {
    if (x - x.round()).abs() < 0.05 {
        format!("{}", x.round() as i64)
    } else {
        format!("{x:.1}")
    }
}

/// 那台的核：主机表 `cpus` 与节点报的取小（都没有 ⇒ None）。
pub fn host_cpus(host: &Host, f: &Facts) -> Option<u32> {
    let table = host.num("max_cpus").filter(|n| *n > 0).map(|n| n as u32);
    match (table, f.cpus.map(|c| c as u32)) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// 给用户留的内存 · 盘（G）：主机表 `mem` · `disk`，没写取默认。
pub fn keep(host: &Host, k: &str) -> f64 {
    host.gate_num(k)
        .or_else(|| DEFAULT_KEEP.iter().find(|(n, _)| *n == k).map(|(_, p)| *p))
        .unwrap_or(0.0)
}

/// 这台能给我们申请的内存总量（G）：内存总量减去给用户留的；总量还没见过 ⇒ None。[`gate`] 与 [`too_big`] 只照这一份算。
fn mem_room(host: &Host, f: &Facts) -> Option<f64> {
    Some(f.mem_total? as f64 / MIB_PER_G - keep(host, "keep_mem"))
}

/// 这一趟此刻装不装得下这台：`want` 这一趟的申请，`ours` 那台上我们已申请的合计（不含这一趟）。
/// 机器那一层照主机表的放行线；判不了当不放行。挑台与挡不挡都调它。
pub fn gate(host: &Host, f: &Facts, want: Want, ours: Want) -> Result<(), Deny> {
    let unknown = |what: &str| Err(Deny::Machine(format!("无法测量{what}，无法判断")));
    let fit = |w: String| Err(Deny::Fit(w));
    let Some(cores) = host_cpus(host, f) else {
        return unknown("核数");
    };
    if ours.cpus + want.cpus > cores {
        return fit(format!("要 {} 核，已申请 {}/{cores}", want.cpus, ours.cpus));
    }
    let keep_mem = keep(host, "keep_mem");
    let Some(avail) = f.mem.map(|m| m as f64 / MIB_PER_G) else {
        return unknown("可用内存");
    };
    if avail - keep_mem < want.mem {
        return fit(format!(
            "要 {}G，剩 {}G（给用户留 {}G）",
            g(want.mem),
            g(avail),
            g(keep_mem)
        ));
    }
    let Some(room) = mem_room(host, f) else {
        return unknown("内存总量");
    };
    if ours.mem + want.mem > room {
        return fit(format!(
            "要 {}G，已申请 {}/{}G",
            g(want.mem),
            g(ours.mem),
            g(room)
        ));
    }
    let keep_disk = keep(host, "keep_disk");
    let Some(disk) = f.disk.map(|m| m as f64 / MIB_PER_G) else {
        return unknown("盘剩余");
    };
    if disk - keep_disk < want.disk {
        return fit(format!(
            "要盘 {}G，剩 {}G（给用户留 {}G）",
            g(want.disk),
            g(disk),
            g(keep_disk)
        ));
    }
    machine(host, f, want.threads, ours.threads).map_err(Deny::Machine)
}

/// 申请超过这台的总量（核或内存总量；总量还没见过 ⇒ None）⇒ 超了哪一样。
pub fn too_big(host: &Host, f: &Facts, want: Want) -> Option<Result<(), String>> {
    let cores = host_cpus(host, f)?;
    let total = mem_room(host, f)?;
    if let Some(pass) = host
        .gate_num("threads")
        .filter(|p| f64::from(want.threads) > *p)
    {
        return Some(Err(format!(
            "记录的 {} 线程（同类实测峰值），{} 的线程放行线 {pass}",
            want.threads, host.name
        )));
    }
    if want.cpus > cores {
        return Some(Err(format!(
            "要 {} 核，{} 一共 {cores} 核",
            want.cpus, host.name
        )));
    }
    if want.mem > total {
        return Some(Err(format!(
            "要内存 {}G，{} 一共 {}G（给用户留 {}G 之后）",
            g(want.mem),
            host.name,
            g(total),
            g(keep(host, "keep_mem"))
        )));
    }
    Some(Ok(()))
}

/// 机器那一层的放行线：压力 · io 压力 · /tmp · 线程。线程：现数 − 我们的 ＋ max(我们的, 在跑各趟记的 `running`) ＋ 这一趟记的 `this`。
fn machine(host: &Host, f: &Facts, this: u32, running: u32) -> Result<(), String> {
    let unknown = |what: &str| Err(format!("无法测量{what}，无法判断"));
    if let Some(pass) = host.gate_num("psi") {
        match f.psi {
            None => return unknown("内存压力"),
            Some(p) if p >= pass => return Err(format!("内存压力 {p}% ≥ {pass}%")),
            _ => {}
        }
    }
    if let Some(pass) = host.gate_num("iopsi") {
        match f.io {
            None => return unknown("磁盘压力"),
            Some(p) if p >= pass => {
                return Err(format!("磁盘压力 {p:.1}% 未放行（放行线 {pass}%）"))
            }
            _ => {}
        }
    }
    if let Some(pass) = host.gate_num("tmp") {
        match f.tmp {
            None => return unknown("/tmp 剩余"),
            Some(m) if (m as f64) < pass * MIB_PER_G => {
                return Err(format!("/tmp 剩余 {:.1}G < {pass}G", m as f64 / MIB_PER_G))
            }
            _ => {}
        }
    }
    if let Some(pass) = host.gate_num("threads") {
        let (Some(now), Some(ours)) = (f.threads, f.ours) else {
            return unknown("账号线程数");
        };
        let mine = ours.max(u64::from(running));
        let want = (now.saturating_sub(ours) + mine + u64::from(this)) as f64;
        if want > pass {
            return Err(format!(
                "账号线程总数 当前 {now}（devsched {ours} · 运行中记录 {running}）＋本次作业 {this} ⇒ {want} > {pass}"
            ));
        }
    }
    Ok(())
}

/// 本机此刻的资源事实（本机那一支自己量）。
pub fn local_facts(dir_for_disk: &std::path::Path) -> Facts {
    let (cpus, mem_total) = probe::totals();
    let mib = |b: Option<u64>| b.map(|b| b / (1024 * 1024));
    Facts {
        cpus,
        mem_total,
        mem: mib(probe::mem_available()),
        psi: probe::psi("/proc/pressure/memory", "avg10"),
        disk: mib(probe::free_bytes(dir_for_disk)),
        tmp: mib(probe::free_bytes(std::path::Path::new("/tmp"))),
        threads: None,
        nproc: None,
        ours: None,
        jobs: 0,
        io: probe::psi("/proc/pressure/io", "avg60"),
        ramdisk_used: None,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::HostTable;

    fn h(line: &str) -> Host {
        HostTable::parse(line).hosts.remove(0)
    }

    #[test]
    fn local_facts_report_the_same_totals_as_the_node() {
        let f = local_facts(std::path::Path::new("/"));
        assert_eq!((f.cpus, f.mem_total), life_core::probe::totals());
        assert!(f.cpus.is_some_and(|c| c >= 1));
    }

    fn facts() -> Facts {
        Facts {
            mem: Some(8 * 1024),
            psi: Some(1.0),
            disk: Some(600 * 1024),
            tmp: Some(4 * 1024),
            threads: Some(50),
            nproc: Some(250),
            ours: Some(10),
            jobs: 1,
            io: Some(5.0),
            ramdisk_used: None,
            cpus: Some(16),
            mem_total: Some(32 * 1024),
            ..Default::default()
        }
    }

    fn want(cpus: u32, mem: f64) -> Want {
        Want {
            cpus,
            mem,
            disk: 0.0,
            threads: 0,
        }
    }

    fn fit(why: &str) -> Result<(), Deny> {
        Err(Deny::Fit(why.into()))
    }

    /// 内存：剩的 − 留给用户的 ≥ 这一趟，写到数；哪个位都一样扣。
    #[test]
    fn memory_must_fit_in_what_is_left_after_the_users_margin() {
        let x = h("x 3 ssh:x keep_mem=2");
        let f = Facts {
            mem: Some(10 * 1024),
            mem_total: Some(64 * 1024),
            ..facts()
        };
        let none = Want::default();
        assert_eq!(
            gate(&x, &f, want(1, 9.0), none),
            fit("要 9G，剩 10G（给用户留 2G）")
        );
        assert_eq!(gate(&x, &f, want(1, 8.0), none), Ok(()));
        // 已申请的合计 ＋ 这一趟 ≤ 总量 − 留的
        assert_eq!(
            gate(&x, &f, want(1, 4.0), want(0, 60.0)),
            fit("要 4G，已申请 60/62G")
        );
        // 没写 mem ⇒ 默认留 2G
        assert!(gate(&h("y 3 ssh:y"), &f, want(1, 9.0), none).is_err());
    }

    /// 核：那台我们已申请的 ＋ 这一趟 ≤ 那台的核（主机表 `cpus` 与节点报的取小）。
    #[test]
    fn cores_count_what_we_already_asked_for() {
        let x = h("x 3 ssh:x");
        let f = Facts {
            cpus: Some(64),
            ..facts()
        };
        assert_eq!(
            gate(&x, &f, want(8, 1.0), want(60, 0.0)),
            fit("要 8 核，已申请 60/64")
        );
        assert_eq!(gate(&x, &f, want(4, 1.0), want(60, 0.0)), Ok(()));
        assert_eq!(
            gate(
                &h("x 3 ssh:x max_cpus=8"),
                &f,
                want(9, 1.0),
                Want::default()
            ),
            fit("要 9 核，已申请 0/8"),
            "主机表写得更小 ⇒ 照它"
        );
    }

    /// 盘：剩的 − 留的 ≥ 这一趟（没写 disk ⇒ 留 10G）。
    #[test]
    fn disk_must_fit_too() {
        let f = Facts {
            disk: Some(12 * 1024),
            ..facts()
        };
        let y = h("y 3 ssh:y");
        let w = Want {
            disk: 3.0,
            ..want(1, 1.0)
        };
        assert_eq!(
            gate(&y, &f, w, Want::default()),
            fit("要盘 3G，剩 12G（给用户留 10G）")
        );
        assert_eq!(gate(&y, &f, want(1, 1.0), Want::default()), Ok(()));
    }

    /// 机器那一层（压力 · io 压力 · /tmp · 线程）照放行线，不按作业；判不了当不放行。
    #[test]
    fn machine_lines_and_unknown_facts() {
        let one = want(1, 1.0);
        let none = Want::default();
        let x = h("x 3 ssh:x psi=25 tmp=2 iopsi=15");
        assert_eq!(gate(&x, &facts(), one, none), Ok(()));
        let m = |f: Facts| gate(&x, &f, one, none);
        assert!(matches!(
            m(Facts {
                psi: Some(25.0),
                ..facts()
            }),
            Err(Deny::Machine(_))
        ));
        assert!(matches!(
            m(Facts {
                tmp: Some(1024),
                ..facts()
            }),
            Err(Deny::Machine(_))
        ));
        assert_eq!(
            m(Facts {
                io: Some(54.0),
                ..facts()
            }),
            Err(Deny::Machine("磁盘压力 54.0% 未放行（放行线 15%）".into()))
        );
        assert!(matches!(
            m(Facts {
                io: None,
                ..facts()
            }),
            Err(Deny::Machine(_))
        ));
        assert!(matches!(
            m(Facts {
                mem: None,
                ..facts()
            }),
            Err(Deny::Machine(_))
        ));
        assert!(matches!(
            m(Facts {
                cpus: None,
                ..facts()
            }),
            Err(Deny::Machine(_))
        ));
        // 线程照记的（同类实测峰值）：现 100 · 我们 20，那台在跑各趟记 30 ⇒ 100 − 20 ＋ max(20, 30) ＋ 这一趟
        let t = h("t 3 ssh:t threads=170");
        let busy = Facts {
            threads: Some(100),
            ours: Some(20),
            ..facts()
        };
        let th = |n: u32| Want { threads: n, ..one };
        let running = Want {
            threads: 30,
            ..none
        };
        assert!(gate(&t, &busy, th(50), running).is_ok(), "110 ＋ 50 ≤ 170");
        let e = gate(&t, &busy, th(70), running).unwrap_err();
        assert!(matches!(e, Deny::Machine(_)), "{e:?}");
        assert!(e.why().contains("本次作业 70"), "{e:?}");
        assert!(
            gate(&t, &busy, th(70), none).is_ok(),
            "在跑的没记线程 ⇒ 我们那一份照现数 20：100 ＋ 70 ≤ 170"
        );
        let y = h("y 3 ssh:y");
        assert_eq!(
            gate(
                &y,
                &Facts {
                    psi: None,
                    tmp: None,
                    threads: None,
                    io: None,
                    ..facts()
                },
                one,
                none
            ),
            Ok(()),
            "psi · tmp · threads · iopsi 没写的不看"
        );
    }

    /// 申请大过那台的总量 ⇒ 说超了哪一样；总量没见过 ⇒ None。
    #[test]
    fn too_big_names_what_is_over() {
        let x = h("x 3 ssh:x keep_mem=2");
        let f = facts(); // 16 核 · 32G
        assert_eq!(too_big(&x, &f, want(1, 30.0)), Some(Ok(())));
        assert!(too_big(&x, &f, want(1, 31.0))
            .unwrap()
            .unwrap_err()
            .contains("内存"));
        assert!(too_big(&x, &f, want(17, 1.0))
            .unwrap()
            .unwrap_err()
            .contains("核"));
        assert_eq!(
            too_big(
                &x,
                &Facts {
                    mem_total: None,
                    ..f
                },
                want(1, 99.0)
            ),
            None
        );
        // 这一趟记的线程比那台的放行线还大 ⇒ 那台永远放不了它（不为它预留）
        let t = h("t 1 ssh:t threads=150");
        let big = Want {
            threads: 200,
            ..want(1, 1.0)
        };
        let e = too_big(&t, &facts(), big).unwrap().unwrap_err();
        assert!(e.contains("200 线程"), "{e}");
        assert_eq!(too_big(&t, &facts(), want(1, 1.0)), Some(Ok(())));
    }
}
