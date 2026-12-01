//! 屏一生（真 Xvfb · x11vnc · openbox，缺了照实跳过）：开屏 → 列得出 → 另一个 `Own` 照样列得出 → 截一张尺寸对 →
//! 点一下、打一段字，屏上的 `xev` 收到 → x11vnc 被杀，屏进程收掉、家没了。挑号：测试那边占着 :900，屏挑 :901。

use crate::hold_tests::sandbox;
use crate::rig;
use std::io::{BufRead, BufReader};

/// 收 x11vnc 用 SIGTERM（它收尾时还掉自己建的共享内存段；SIGKILL 杀的每趟漏几段，攒满 `shmmni` 后这台再起不来 x11vnc），
/// 等屏进程收完，核 x11vnc 建的段都还了。
pub(crate) fn stop_vnc_and_check_shm(live: rig::Live) -> i32 {
    let vnc = live
        .children
        .iter()
        .find(|(n, _)| *n == "x11vnc")
        .expect("屏带起了 x11vnc")
        .1;
    unsafe {
        libc::kill(vnc as i32, libc::SIGTERM);
    }
    let code = live.join();
    let left = shm_made_by(vnc);
    assert!(
        left.is_empty(),
        "x11vnc（{vnc}）退了还留着共享内存段：{left:?}"
    );
    code
}

/// `/proc/sysvipc/shm` 里建它的进程是 `pid` 的那几段（shmid）。
fn shm_made_by(pid: u32) -> Vec<String> {
    let table = std::fs::read_to_string("/proc/sysvipc/shm").expect("读得到 /proc/sysvipc/shm");
    let mut rows = table.lines();
    let head: Vec<&str> = rows.next().unwrap_or("").split_whitespace().collect();
    let col = |name: &str| {
        head.iter()
            .position(|h| *h == name)
            .unwrap_or_else(|| panic!("/proc/sysvipc/shm 没有 {name} 那一列：{head:?}"))
    };
    let (id, cpid) = (col("shmid"), col("cpid"));
    let pid = pid.to_string();
    rows.filter_map(|r| {
        let f: Vec<&str> = r.split_whitespace().collect();
        (f.get(cpid) == Some(&pid.as_str())).then(|| f[id].to_string())
    })
    .collect()
}

/// 读 `xev` 的输出直到见到 `want` 里每一样（期限内），交回没见到的。
fn heard_all(out: std::process::ChildStdout, want: &[&str]) -> Vec<String> {
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                return;
            }
        }
    });
    let mut left: Vec<String> = want.iter().map(|s| s.to_string()).collect();
    let until = std::time::Instant::now() + guard_core::wall::CEILING;
    while !left.is_empty() {
        let Some(wait) = until.checked_duration_since(std::time::Instant::now()) else {
            break;
        };
        match rx.recv_timeout(wait) {
            Ok(line) => left.retain(|w| !line.contains(w.as_str())),
            Err(_) => break,
        }
    }
    left
}

#[tokio::test(flavor = "multi_thread")]
async fn a_screen_lives_is_listed_is_seen_takes_input_and_goes_when_a_child_dies() {
    if rig::skip("屏一生") {
        return;
    }
    let lock900 = rig::hold_900();
    eprintln!(
        "占 :900：{:?} · 锁里写的 {:?} · 本进程 {} · :900 空吗 {}",
        lock900,
        std::fs::read_to_string("/tmp/.X900-lock"),
        std::process::id(),
        crate::platform::x_display::free(900)
    );
    let (own, data) = sandbox("life");
    let (w, h) = (640u16, 480u16);
    let live = rig::open(&own, "life1", w, h);
    // :900 被占着（测试这边占的，或别人活着占着）⇒ 屏挑它之后的空号；从不落进测试的号段。
    assert!(
        live.display > 900,
        "测试那边占着 :900，屏挑它之后的：{}",
        live.display
    );
    assert!(lock900.is_some() || !crate::platform::x_display::free(900));
    assert_eq!(crate::home::alive(&own).len(), 1, "列得出");
    let d = data.to_string_lossy().into_owned();
    let other =
        crate::platform::fs::Own::issue_with(&move |k| (k == "CCM_DATA_DIR").then(|| d.clone()));
    assert_eq!(
        crate::home::alive(&other).len(),
        1,
        "另一个进程（新的 Own）照样列得出"
    );

    let shot = crate::look::shot(&own, "life1", None)
        .await
        .expect("截一张");
    assert_eq!((shot.width, shot.height), (w, h), "尺寸对");
    framebuffer_bytes_reach_a_viewer(&own, "life1", w, h).await;
    // 屏只给带口令的连：不带 XAUTHORITY 连屏被拒，带上就成。
    let xauth = crate::home::find(&own, "life1").expect("列得出").xauth;
    let probe = |with: bool| {
        let mut c = std::process::Command::new("xdpyinfo");
        c.env("DISPLAY", format!(":{}", live.display))
            .env_remove("XAUTHORITY");
        c.env("HOME", "/nonexistent")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        if with {
            c.env("XAUTHORITY", &xauth);
        }
        c.status().map(|s| s.success()).unwrap_or(false)
    };
    if crate::run::on_path("xdpyinfo", std::env::var_os("PATH").as_deref()) {
        assert!(!probe(false), "不带口令连屏被拒");
        assert!(probe(true), "带上口令就连得上");
    } else {
        eprintln!("跳过口令那一条：这台没有 xdpyinfo");
    }

    let mut xev = rig::xev(live.display, &xauth, w, h);
    let out = xev.stdout.take().unwrap();
    // 等窗口出来（画面不再变）再动。
    crate::look::wait_stable(&own, "life1", 500, 10_000)
        .await
        .expect("等画面不再变");
    crate::act::act(
        &own,
        "life1",
        &crate::act::Act::Click {
            x: 100,
            y: 100,
            button: crate::act::Button::Left,
            double: false,
        },
    )
    .await
    .expect("点一下");
    crate::act::act(&own, "life1", &crate::act::Act::Type("ab".into()))
        .await
        .expect("打一段字");
    crate::act::act(
        &own,
        "life1",
        &crate::act::Act::Scroll {
            x: 100,
            y: 100,
            down: true,
            steps: 1,
        },
    )
    .await
    .expect("滚一格");
    crate::act::act(
        &own,
        "life1",
        &crate::act::Act::Drag {
            from: (50, 50),
            to: (200, 200),
        },
    )
    .await
    .expect("拖");
    let mut want = vec![
        "ButtonPress",
        "keysym 0x61, a",
        "keysym 0x62, b",
        "button 5",
        "ButtonRelease",
    ];
    let path = std::env::var_os("PATH");
    if crate::run::on_path("xdotool", path.as_deref()) {
        crate::act::act_on(
            &own,
            "life1",
            &crate::act::Act::Type("中".into()),
            path.as_deref(),
        )
        .await
        .expect("非 Latin-1 经 xdotool 打");
        want.push("\"中\"");
    } else {
        eprintln!("跳过非 Latin-1 打字那一条：这台没有 xdotool");
    }
    let left = heard_all(out, &want);
    let _ = xev.kill();
    let _ = xev.wait();
    assert!(left.is_empty(), "xev 没收到：{left:?}");

    // 等像这张图：同一张立刻满足；换一张（尺寸对、像素全反）到期回到期。
    crate::look::wait_stable(&own, "life1", 500, 10_000)
        .await
        .expect("等画面不再变");
    let now = crate::look::shot(&own, "life1", None)
        .await
        .expect("截一张");
    let png = std::fs::read(&now.path).unwrap();
    assert!(matches!(
        crate::look::wait_like(&own, "life1", &png, 2.0, 5_000)
            .await
            .unwrap(),
        crate::look::Waited::Met
    ));
    let other = inverted(&png);
    assert!(matches!(
        crate::look::wait_like(&own, "life1", &other, 2.0, 500)
            .await
            .unwrap(),
        crate::look::Waited::TimedOut
    ));

    // x11vnc 退了 ⇒ 屏进程收掉、家没了。
    assert_eq!(stop_vnc_and_check_shm(live), 1, "子进程退了，屏进程以 1 收");
    assert!(crate::home::alive(&own).is_empty(), "列不出了");
    assert!(!data.join("screens").join("life1").exists(), "家没了");
    if let Some(l) = lock900 {
        let _ = std::fs::remove_file(l);
    }
}

/// 一张 PNG 的像素全反（同尺寸的另一张图）。
fn inverted(png_bytes: &[u8]) -> Vec<u8> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(png_bytes));
    dec.set_transformations(png::Transformations::EXPAND);
    let mut r = dec.read_info().unwrap();
    let mut buf = vec![0; r.output_buffer_size().unwrap()];
    let info = r.next_frame(&mut buf).unwrap();
    let px: Vec<u8> = buf[..info.buffer_size()].iter().map(|b| 255 - b).collect();
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, info.width, info.height);
        e.set_color(info.color_type);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&px).unwrap();
    }
    out
}

/// 经开 · 对拷（本机直连与 `--screen-attach` 同一份）看真屏：查看器那头收到 `RFB 003.008`，走完握手（None · 共享）收到 ServerInit
/// （宽高对得上），要一帧整屏，收到 FramebufferUpdate 与至少一块画面的字节。
async fn framebuffer_bytes_reach_a_viewer(own: &crate::platform::Own, id: &str, w: u16, h: u16) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let (gate, server) = crate::attach::open(own, id, false)
        .await
        .expect("连得上这块屏");
    let (mut viewer, far) = tokio::io::duplex(1 << 20);
    let (r, wr) = tokio::io::split(far);
    let pump = tokio::spawn(async move { crate::attach::pump(r, wr, server, gate).await });
    let within = guard_core::wall::CEILING;
    let mut version = [0u8; 12];
    tokio::time::timeout(within, viewer.read_exact(&mut version))
        .await
        .expect("版本行")
        .unwrap();
    assert_eq!(&version, b"RFB 003.008\n");
    viewer.write_all(b"RFB 003.008\n").await.unwrap();
    // 安全类型列表：数 ＋ 那几样；选 None（1），读结果（4 字节 0）。
    let n = tokio::time::timeout(within, viewer.read_u8())
        .await
        .unwrap()
        .unwrap();
    let mut types = vec![0u8; usize::from(n)];
    viewer.read_exact(&mut types).await.unwrap();
    assert!(types.contains(&1), "屏给 None：{types:?}");
    viewer.write_all(&[1]).await.unwrap();
    assert_eq!(viewer.read_u32().await.unwrap(), 0, "安全握手过了");
    viewer.write_all(&[1]).await.unwrap(); // ClientInit：共享
    let (fw, fh) = (
        viewer.read_u16().await.unwrap(),
        viewer.read_u16().await.unwrap(),
    );
    assert_eq!((fw, fh), (w, h), "ServerInit 的宽高就是这块屏");
    let mut pf = [0u8; 16];
    viewer.read_exact(&mut pf).await.unwrap();
    let name_len = viewer.read_u32().await.unwrap();
    let mut name = vec![0u8; name_len as usize];
    viewer.read_exact(&mut name).await.unwrap();
    // 要一帧整屏（非增量）。
    let mut req = vec![3u8, 0, 0, 0, 0, 0];
    req.extend_from_slice(&w.to_be_bytes());
    req.extend_from_slice(&h.to_be_bytes());
    viewer.write_all(&req).await.unwrap();
    let t = tokio::time::timeout(within, viewer.read_u8())
        .await
        .expect("一帧")
        .unwrap();
    assert_eq!(t, 0, "FramebufferUpdate");
    let _pad = viewer.read_u8().await.unwrap();
    let rects = viewer.read_u16().await.unwrap();
    assert!(rects >= 1, "至少一块");
    let mut head = [0u8; 12];
    viewer.read_exact(&mut head).await.unwrap();
    let mut some = [0u8; 64];
    let got = tokio::time::timeout(within, viewer.read(&mut some))
        .await
        .expect("画面字节")
        .unwrap();
    assert!(got > 0, "收到画面字节");
    drop(viewer);
    let _ = tokio::time::timeout(within, pump).await;
}
