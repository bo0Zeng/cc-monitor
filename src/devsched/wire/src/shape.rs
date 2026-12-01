//! 帧形：从 `samples()` 序列化出来的键与 JSON 类型；协议指纹是它的摘要，FRAMES.md 是它的文字版。

use crate::frame::{samples, Frame};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

/// 值是一组固定名字的键：帧形里列出全部取值。
const ENUM_PATHS: &[&str] = &["out.stream", "exit.stop", "exit.breach"];
/// 键不固定的对象（名 → 值）。
const MAP_PATHS: &[&str] = &["job.env", "job.services[].env"];

/// 各帧谁发、什么意思。
const FRAME_DOC: &[(&str, &str, &str)] = &[
    ("hello", "节点 → 调度端", "连接建立后发送的第一帧；`proto` 与调度端的指纹不同时，调度端不分派作业"),
    ("facts", "节点 → 调度端", "资源事实：hello 之后发送一次，此后每收到一次 beat 回复一次；无法获取的字段为 null"),
    ("job", "调度端 → 节点", "分派作业：节点在 `<根>/projects/<project>/<tree>/<rel>` 中启动 `argv`，环境为 `env` 加上节点设置的 TMPDIR、HOME、PATH（`path` 在前）、服务的套接字变量与 DEVSCHED_JOB（本次作业的标识）"),
    ("out", "节点 → 调度端", "作业的一段输出（非 UTF-8 的字节以替换字符写出）"),
    ("exit", "节点 → 调度端", "作业结束：仅当 `stop` = done 时，`code` 是命令自身的退出码"),
    ("stop", "调度端 → 节点", "停止作业：整个进程组一并停止，回复 exit（stop = stopped）"),
    ("beat", "调度端 → 节点", "心跳，调度端每 5 秒发送一次；节点超过 hello 中报告的时限仍未收到时，停止该连接上的作业"),
    ("cancel", "调度端 → 节点", "取消该连接上的全部作业（调用方已退出或调度进程收到信号）：节点按停止作业的方式整组停止，各回复 exit（stop = stopped）；此后该连接断开或心跳超时均不视为断线（不记录 `state/lost`）"),
    ("clean", "调度端 → 节点", "删除 `<根>/projects/<project>/<tree>` 及该树的构建产物目录"),
    ("clean_cache", "调度端 → 节点", "删除 `<根>/cache/<name>`（单项缓存）；有作业或服务的变量指向它或其子路径时不删除，回复 error"),
    ("fetch", "调度端 → 节点", "让节点把 `archives` 下载到 `<根>/env/<dir>/`：下载、校验 sha256、按 strip 解包，`.conda` 将占位前缀替换为该目录（不启动外部程序）；开始前清空该目录，任一步失败即删除该目录；完成后回复 fetched。`feed` 为 true 时，字节由调度端随后经 feed 帧发送，节点不自行下载"),
    ("feed", "调度端 → 节点", "为 `feed` 模式的 fetch 发送一段字节，按 `archives` 的顺序逐个归档包发送；节点收到后写入该归档包的临时文件，发送完毕后按与自行下载相同的流程校验并解包；连接断开时该归档包未传输完成，回复 fetched 并附原因"),
    ("fetched", "节点 → 调度端", "回复 fetch：`error` 为 null 表示已下载并解包；否则为完整的原因说明（哪一个归档包、哪一步、原因）"),
    ("error", "双向", "无法以响应帧表达的错误；能确定所属作业时带 `job`"),
];

/// 各键的说明。
const FIELD_DOC: &[(&str, &str)] = &[
    ("hello.proto", "协议指纹（本文件开头所列）"),
    ("hello.version", "节点版本"),
    ("hello.root", "节点的根目录（`--root`）"),
    ("hello.heartbeat_timeout_s", "心跳时限，秒"),
    ("hello.root_id", "根目录的属主标识（`<根>/state/root-id`）：与调度端上次记录的不同，表示该主机的根目录已更换（被清理或重启后丢失），调度端作废该主机的记录"),
    ("facts.mem", "可用内存，MiB"),
    ("facts.psi", "内存压力 some avg10，百分数"),
    ("facts.disk", "根目录所在磁盘的剩余空间，MiB；该文件系统设有用户配额且可读取时，与配额剩余取较小值"),
    ("facts.tmp", "/tmp 剩余空间，MiB"),
    ("facts.threads", "本账号当前的线程数"),
    ("facts.nproc", "RLIMIT_NPROC"),
    ("facts.ours", "节点名下（含节点自身）的线程数"),
    ("facts.jobs", "该主机当前运行中的作业数"),
    ("facts.io", "io 压力 some avg60（`/proc/pressure/io`），百分数"),
    ("facts.ramdisk_used", "devsched 在内存盘中的占用，MiB；节点本次启动后尚未测量时为 null"),
    ("facts.cpus", "可用核数（本进程的亲和集合与 cgroup 配额）"),
    ("facts.mem_total", "内存总量，MiB（`MemTotal` 与 cgroup `memory.max` 取较小值）"),
    ("facts.ramdisk_max", "各内存盘目录生效上限之和，MiB（每个目录取主机表上限与「配额 − 本账号在该处的其他占用」中的较小值）；没有任何目录的上限已知时为 null"),
    ("facts.disk_quota", "根目录所在文件系统上本账号的配额剩余，MiB（`disk` 已与它取较小值）；无配额或无法读取时为 null"),
    ("facts.root_used", "根目录合计占用，MiB；尚未测量时为 null"),
    ("facts.projects", "各项目的占用"),
    ("facts.projects[].name", "项目名"),
    ("facts.projects[].disk_used", "`<根>/projects/<项目>` 的占用，MiB；尚未测量时为 null"),
    ("facts.projects[].ramdisk_used", "该项目在各内存盘目录中的占用，MiB；尚未测量时为 null"),
    ("facts.usage_s", "根目录与各项目的占用是多少秒前测量的；尚未测量时为 null"),
    ("facts.cpus_online", "整机在线的核数；无法读取时为 null"),
    ("facts.affinity", "本进程的 CPU 亲和集合（`0-63,96` 格式）；无法读取时为 null"),
    ("facts.cgroup", "节点所在的 cgroup 路径（`/proc/self/cgroup` 中 `0::` 之后的部分）；无法读取时为 null"),
    ("facts.cgroups", "从节点所在层级向上到根的各级 cgroup 的限额与用量（每级一项）"),
    ("facts.cgroups[].path", "该级 cgroup 的路径（从节点所在层级向上到根）"),
    ("facts.cgroups[].cpu_max", "该级 `cpu.max` 的原始内容；无此文件时为 null"),
    ("facts.cgroups[].memory_high", "该级 `memory.high` 的原始内容；无此文件时为 null"),
    ("facts.cgroups[].memory_max", "该级 `memory.max` 的原始内容；无此文件时为 null"),
    ("facts.cgroups[].memory_current", "该级 `memory.current`，字节；无此文件时为 null"),
    ("job.job", "作业编号（同一连接内唯一）"),
    ("job.project", "项目名"),
    ("job.tree", "树名；为空时在 `<根>/env` 中启动（环境核对与补装），忽略 project 与 rel"),
    ("job.rel", "树中的相对目录（为空表示树根）"),
    ("job.argv", "命令数组"),
    ("job.env", "传给作业的环境变量（名 → 值，空值也会设置）"),
    ("job.nice", "nice 值"),
    ("job.path", "排在 PATH 最前面的若干路径（该主机上的绝对路径），其后接 env 中的 PATH，未提供时接节点自身的 PATH"),
    ("job.services", "本次作业需要的常驻服务：按 key 去重，未运行时启动一份（仅主节点），节点退出时才停止；因内存或内存压力条件停止作业时一并停止"),
    ("job.services[].key", "去重键"),
    ("job.services[].cmd", "传给 `sh -c` 的命令字符串"),
    ("job.services[].env", "服务的环境变量（另有 HOME 与 PATH）"),
    ("job.services[].path", "服务 PATH 最前面的若干路径"),
    ("job.services[].sock", "设置后，节点分配一个节点专用的 Unix 套接字路径，经此变量传给服务及使用该服务的作业（不开放 TCP 端口）"),
    ("job.ramdisk", "构建产物目录放在内存盘中；null 表示仍放在树中"),
    ("job.ramdisk.dir", "该主机的内存盘目录（绝对路径）"),
    ("job.ramdisk.max", "devsched 在其中的合计上限，MiB（节点再与用户配额取较小值）：超出时先从最久未使用的一份开始删除，直到低于上限；无法删除（其余均在使用中）时，本次作业改用磁盘，并先在标准错误输出一行途中说明"),
    ("job.ramdisk.builds", "相对 `<根>/projects/<project>/` 的构建产物目录：启动作业前替换为指向 `<dir>/<project>/<相同相对路径>` 的链接"),
    ("job.sandbox", "本次作业在沙箱中启动；null 表示直接启动。`tree` 为空的环境作业（核对、补装、删除）也会携带，`rw` 为空；预热作业不携带"),
    ("job.sandbox.prog", "启动沙箱的程序名（主机表 `sandbox=` 的值）：节点在作业的 PATH 中查找，找不到时拒绝本次作业，停止原因为 spawn；环境作业找不到时直接启动（核对正是为了安装它）"),
    ("job.sandbox.rw", "可写路径，相对 `<根>/projects/<project>/`（树与树外的构建产物目录）；另外本次作业的临时目录、`<根>/cache`、内存盘中该项目的目录也可写，环境作业另有 `<根>/env` 与 `<根>/projects/<project>`；其余路径只读，家目录被遮蔽"),
    ("out.job", "作业编号"),
    ("out.stream", "输出流"),
    ("out.data", "该段输出"),
    ("exit.job", "作业编号"),
    ("exit.code", "退出码；被信号终止时折算为 128 ＋ 信号值；stop ≠ done 时为 null"),
    ("exit.cpu_ms", "实测：本次作业整个进程组消耗的 CPU 毫秒数（垫片收集其下全部进程的 rusage）；未能运行时为 null"),
    ("exit.mem_mib", "实测：监控时（每 2 秒一次）测得的本次作业整个进程组常驻内存最大值，MiB；未测得时为 null"),
    ("exit.threads", "实测：监控时（每 2 秒一次）测得的本次作业整个进程组线程数最大值；未测得时为 null"),
    ("exit.stop","停止原因：done 正常结束；stopped 被停止；breach 触发资源条件（内存、内存压力、磁盘、io）；threads 触发线程或进程数条件，或作业无法创建子进程；spawn 无法启动进程；heartbeat 心跳中断；tmp_path 临时目录路径过长"),
    ("exit.breach", "节点因 `--on` 中哪一种条件停止（与写法中的种类名完全一致）；不是因条件停止时为 null"),
    ("stop.job", "作业编号"),
    ("clean.project", "项目名"),
    ("clean.tree", "树名"),
    ("clean_cache.name", "缓存项名（单段目录名）"),
    ("fetch.id", "请求编号（同一连接内唯一），fetched 以它回复"),
    ("fetch.dir", "环境项的目录名（单段目录名）"),
    ("fetch.archives", "若干归档包，按顺序解包到同一个目录"),
    ("fetch.archives[].url", "https://、http:// 或 file://；按后缀决定解包方式（支持的种类见 devsched-fetch 的 kind）"),
    ("fetch.archives[].sha256", "64 位小写十六进制"),
    ("fetch.archives[].strip", "解包时去掉的前导目录层数"),
    ("fetch.feed", "true 表示字节由调度端经 feed 帧发送（该主机无法自行下载时），false 表示节点自行下载"),
    ("feed.id", "所属 fetch 的编号"),
    ("feed.data", "该段原始字节的 base64（最多 `FEED_CHUNK` 字节）"),
    ("feed.end", "null 表示该归档包还有后续；\"\" 表示该归档包已发送完毕；其他值为调度端发送失败的完整原因，之后不再发送"),
    ("fetched.id", "所回复的 fetch 的编号"),
    ("fetched.error", "null 表示成功；否则为完整的原因说明"),
    ("error.job", "作业编号；无法确定时为 null"),
    ("error.msg", "说明"),
];

/// 一个键：出现过的 JSON 类型，与固定取值（只 ENUM_PATHS 记）。
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Field {
    pub types: BTreeSet<String>,
    pub values: BTreeSet<String>,
}

/// 帧名 → 键路径 → 键。
pub type Shape = BTreeMap<String, BTreeMap<String, Field>>;

pub fn shape_of(frames: &[Frame]) -> Shape {
    let values: Vec<Value> = frames
        .iter()
        .map(|f| serde_json::to_value(f).expect("帧总序列化得了"))
        .collect();
    shape_of_values(&values)
}

pub fn shape_of_values(values: &[Value]) -> Shape {
    let mut s = Shape::new();
    for v in values {
        let Some(o) = v.as_object() else { continue };
        let name = o
            .get("t")
            .and_then(|t| t.as_str())
            .unwrap_or("?")
            .to_string();
        let fields = s.entry(name.clone()).or_default();
        for (k, x) in o {
            if k == "t" {
                continue;
            }
            walk(fields, &format!("{name}.{k}"), x);
        }
    }
    s
}

fn json_type(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "bool",
        Value::Number(n) if n.is_f64() => "float",
        Value::Number(_) => "int",
        Value::String(_) => "str",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn walk(fields: &mut BTreeMap<String, Field>, path: &str, v: &Value) {
    let f = fields.entry(path.to_string()).or_default();
    if MAP_PATHS.contains(&path) {
        f.types.insert("map<str,str>".into());
        return;
    }
    f.types.insert(json_type(v).into());
    if ENUM_PATHS.contains(&path) {
        if let Value::String(s) = v {
            f.values.insert(s.clone());
        }
    }
    match v {
        Value::Array(xs) => {
            for x in xs {
                walk(fields, &format!("{path}[]"), x);
            }
        }
        Value::Object(o) => {
            for (k, x) in o {
                walk(fields, &format!("{path}.{k}"), x);
            }
        }
        _ => {}
    }
}

/// 帧形的规范文字（指纹就是它的摘要）。
pub fn canonical(s: &Shape) -> String {
    let mut out = String::new();
    for (name, fields) in s {
        out.push_str(name);
        out.push('\n');
        for (path, f) in fields {
            out.push_str(&format!(
                "  {path} {}{}\n",
                f.types.iter().cloned().collect::<Vec<_>>().join("|"),
                if f.values.is_empty() {
                    String::new()
                } else {
                    format!(
                        " {{{}}}",
                        f.values.iter().cloned().collect::<Vec<_>>().join(",")
                    )
                }
            ));
        }
    }
    out
}

/// FNV-1a 64 位摘要，十六进制 16 位。
pub fn digest(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// 指纹摘的那一份：帧形 ＋ 节点命令行的旗名单（两样都是调度端与节点的契约）。
pub fn contract(s: &Shape, flags: &[&str]) -> String {
    format!("{}node-flags {}\n", canonical(s), flags.join(" "))
}

pub fn fingerprint_of(s: &Shape) -> String {
    digest(contract(s, crate::NODE_FLAGS).as_bytes())
}

/// 一份节点程序的构建：`<协议指纹>-<程序文件整份的摘要前 8 位>`。调度端摘本机那一份记推过，节点摘自己分主节点锁 · 套接字 · 作业记录，
/// 只改了节点、不改帧的两份程序构建不同。
pub fn build(program: &[u8]) -> String {
    format!("{}-{}", proto(), &digest(program)[..8])
}

/// 这一版的协议指纹。
pub fn proto() -> &'static str {
    static P: OnceLock<String> = OnceLock::new();
    P.get_or_init(|| fingerprint_of(&shape_of(&samples())))
}

/// FRAMES.md 的全文。
pub fn frames_md() -> String {
    let s = shape_of(&samples());
    let mut out = String::new();
    out.push_str("# 帧形一览\n\n");
    out.push_str("由 `devsched-wire` 的类型生成，请勿手动修改；修改帧之后，带 `DEVSCHED_WIRE_BLESS=1` 重新运行 devsched-wire 的 frames_md 测试以重新生成。\n\n");
    out.push_str(&format!("协议指纹：`{}`\n\n", proto()));
    out.push_str("一条连接（标准输入 / 输出）上每行一个 JSON 对象，`t` 是帧名。类型中的 `T|null` 表示可省略的字段。\n");
    for (name, dir, what) in FRAME_DOC {
        out.push_str(&format!("\n## {name}\n\n{dir}。{what}。\n\n"));
        let fields = s.get(*name);
        match fields {
            Some(fields) if !fields.is_empty() => {
                out.push_str("| 键 | 类型 | 说明 |\n|---|---|---|\n");
                for (path, f) in fields {
                    let key = path.strip_prefix(&format!("{name}.")).unwrap_or(path);
                    let mut ty = f.types.iter().cloned().collect::<Vec<_>>().join("\\|");
                    if !f.values.is_empty() {
                        ty.push_str(&format!(
                            "：{}",
                            f.values.iter().cloned().collect::<Vec<_>>().join(" · ")
                        ));
                    }
                    let note = if path.ends_with("[]") {
                        "每一项"
                    } else {
                        FIELD_DOC
                            .iter()
                            .find(|(p, _)| p == path)
                            .map(|(_, n)| *n)
                            .unwrap_or("")
                    };
                    out.push_str(&format!("| `{key}` | {ty} | {note} |\n"));
                }
            }
            _ => out.push_str("无其他键。\n"),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 旗名单进指纹：名单变了指纹跟着变。
    #[test]
    fn node_flags_feed_the_fingerprint() {
        let s = shape_of(&samples());
        assert_eq!(proto(), digest(contract(&s, crate::NODE_FLAGS).as_bytes()));
        let mut more = crate::NODE_FLAGS.to_vec();
        more.push("--new-flag");
        assert_ne!(contract(&s, &more), contract(&s, crate::NODE_FLAGS));
        assert_ne!(proto(), digest(canonical(&s).as_bytes()), "只摘帧形不算");
    }

    #[test]
    fn docs_cover_exactly_the_shape() {
        let s = shape_of(&samples());
        let names: BTreeSet<&str> = s.keys().map(|k| k.as_str()).chain(["beat"]).collect();
        let documented: BTreeSet<&str> = FRAME_DOC.iter().map(|(n, _, _)| *n).collect();
        assert_eq!(names, documented);
        assert_eq!(documented, Frame::NAMES.iter().copied().collect());
        let paths: BTreeSet<&str> = s
            .values()
            .flat_map(|f| f.keys().map(|k| k.as_str()))
            .filter(|p| !p.ends_with("[]"))
            .collect();
        let doc_paths: BTreeSet<&str> = FIELD_DOC.iter().map(|(p, _)| *p).collect();
        assert_eq!(paths, doc_paths, "FIELD_DOC 跟帧形对不上");
    }

    #[test]
    fn enums_list_every_value() {
        let s = shape_of(&samples());
        assert_eq!(
            s["exit"]["exit.stop"].values.len(),
            crate::frame::StopReason::ALL.len()
        );
        assert_eq!(
            s["exit"]["exit.breach"].values.len(),
            crate::Kind::ALL.len()
        );
        assert_eq!(s["out"]["out.stream"].values.len(), 2);
    }
}
