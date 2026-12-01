//! 看与等：截图存成 PNG 放进家的 `shots/`（回路径与宽高，不回图）；等画面不再变 · 等像这张图，有期限。

use crate::platform::fs::Own;
use crate::rfb::Rfb;
use copy_core::copy_text;
use copy_core::said::Said;
use std::time::Duration;

/// 一块区域（屏上的像素坐标）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
}

/// 截好的一张。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shot {
    pub path: String,
    pub width: u16,
    pub height: u16,
}

/// 截图那一份的声明（后端写成 PNG、只交路径，不读它）。
const SHOT_DOC: crate::common::own_state::Doc<Vec<u8>> =
    crate::common::own_state::Doc::of(&relay_route_core::SCREEN_SHOT_FILE);

/// 等的缺省与上限（毫秒）。
pub const WAIT_DEFAULT_MS: u64 = 10_000;
pub const WAIT_MAX_MS: u64 = 60_000;
pub const QUIET_DEFAULT_MS: u64 = 500;
pub const TOLERANCE_DEFAULT: f64 = 2.0;

/// 等到期了。
#[derive(Debug)]
pub enum Waited {
    Met,
    TimedOut,
}

fn sock(own: &Own, id: &str) -> Result<std::path::PathBuf, Said> {
    if crate::home::find(own, id).is_none() {
        return Err(Said::new(
            "no_screen",
            copy_text("beScreens.screen.none", &[("id", id)]),
        ));
    }
    crate::home::sock_of(own, id)
}

/// 截一张（整屏或一块）：存进 `shots/<时刻>.png`。
pub async fn shot(own: &Own, id: &str, region: Option<Region>) -> Result<Shot, Said> {
    let mut rfb = Rfb::connect(&sock(own, id)?).await?;
    rfb.full_frame().await?;
    let r = clip(region, rfb.width, rfb.height);
    let png = encode(&rfb, r)?;
    rfb.close().await;
    let dir = crate::home::shots_of(own, id)?;
    let name = format!("{}.png", crate::common::time::now_ms());
    let path = dir.join(&name)?;
    let held = own.lock(&dir)?;
    own.write(&path, &held, &png)?;
    tracing::debug!("截了一张：{}（{}）", path.as_path().display(), SHOT_DOC.rel);
    Ok(Shot {
        path: path.as_path().display().to_string(),
        width: r.width,
        height: r.height,
    })
}

/// 区域收进屏里（没给 ⇒ 整屏）。
fn clip(region: Option<Region>, w: u16, h: u16) -> Region {
    let Some(r) = region else {
        return Region {
            x: 0,
            y: 0,
            width: w,
            height: h,
        };
    };
    let x = r.x.min(w.saturating_sub(1));
    let y = r.y.min(h.saturating_sub(1));
    Region {
        x,
        y,
        width: r.width.min(w - x).max(1),
        height: r.height.min(h - y).max(1),
    }
}

/// 那一块像素（BGRA）→ PNG（RGB）。
fn encode(rfb: &Rfb, r: Region) -> Result<Vec<u8>, Said> {
    let rgb = rgb_of(&rfb.pixels, rfb.width, r);
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, r.width as u32, r.height as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc
            .write_header()
            .map_err(|e| Said::with_raw(copy_text("beScreens.shot.encode", &[]), e))?;
        w.write_image_data(&rgb)
            .map_err(|e| Said::with_raw(copy_text("beScreens.shot.encode", &[]), e))?;
    }
    Ok(out)
}

fn rgb_of(bgra: &[u8], width: u16, r: Region) -> Vec<u8> {
    let mut rgb = Vec::with_capacity(r.width as usize * r.height as usize * 3);
    for y in r.y as usize..(r.y + r.height) as usize {
        for x in r.x as usize..(r.x + r.width) as usize {
            let at = (y * width as usize + x) * 4;
            let p = bgra.get(at..at + 4).unwrap_or(&[0, 0, 0, 0]);
            rgb.extend_from_slice(&[p[2], p[1], p[0]]);
        }
    }
    rgb
}

/// 读一张 PNG 成 RGB（宽 · 高 · 像素）。
fn decode(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), Said> {
    let bad =
        |e: &dyn std::fmt::Display| Said::with_raw(copy_text("beScreens.wait.badImage", &[]), e);
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().map_err(|e| bad(&e))?;
    let mut buf = vec![0; reader.output_buffer_size().unwrap_or(0)];
    let info = reader.next_frame(&mut buf).map_err(|e| bad(&e))?;
    let ch = info.color_type.samples();
    let mut rgb = Vec::with_capacity(info.width as usize * info.height as usize * 3);
    for px in buf[..info.buffer_size()].chunks(ch) {
        match ch {
            1 | 2 => rgb.extend_from_slice(&[px[0], px[0], px[0]]),
            _ => rgb.extend_from_slice(&px[..3]),
        }
    }
    Ok((info.width, info.height, rgb))
}

/// 两份同尺寸 RGB 逐像素各通道差的平均。
pub fn mean_diff(a: &[u8], b: &[u8]) -> f64 {
    if a.is_empty() || a.len() != b.len() {
        return f64::INFINITY;
    }
    let sum: u64 = a
        .iter()
        .zip(b)
        .map(|(x, y)| u64::from(x.abs_diff(*y)))
        .sum();
    sum as f64 / a.len() as f64
}

/// 等画面不再变：连着 `quiet_ms` 没有更新 ⇒ 满足；`within_ms` 到了 ⇒ 到期。
pub async fn wait_stable(
    own: &Own,
    id: &str,
    quiet_ms: u64,
    within_ms: u64,
) -> Result<Waited, Said> {
    let mut rfb = Rfb::connect(&sock(own, id)?).await?;
    rfb.full_frame().await?;
    let got = settle(&mut rfb, quiet_ms, within_ms).await;
    rfb.close().await;
    got
}

/// 在连着的这一条上等画面稳下来：连着 `quiet_ms` 没有画面更新 ⇒ 满足；`within_ms` 到了 ⇒ 到期。
/// 收到的更新都画进 `rfb` 手上那一份（等完它就是此刻的画面）。`screen-wait` 与 `screen-act` 动完都用这一个等法。
pub async fn settle(rfb: &mut Rfb, quiet_ms: u64, within_ms: u64) -> Result<Waited, Said> {
    let quiet = millis(quiet_ms);
    let all = bounded(within_ms, async {
        loop {
            match tokio_timeout(quiet, rfb.next_change()).await {
                Err(()) => return Ok::<(), Said>(()),
                Ok(r) => {
                    r?;
                }
            }
        }
    })
    .await;
    match all {
        Some(r) => r.map(|()| Waited::Met),
        None => Ok(Waited::TimedOut),
    }
}

/// 等像这张图（同尺寸整屏，平均差 ≤ `tolerance`）。
pub async fn wait_like(
    own: &Own,
    id: &str,
    png: &[u8],
    tolerance: f64,
    within_ms: u64,
) -> Result<Waited, Said> {
    let (w, h, want) = decode(png)?;
    let mut rfb = Rfb::connect(&sock(own, id)?).await?;
    rfb.full_frame().await?;
    if (w, h) != (rfb.width as u32, rfb.height as u32) {
        let got = format!("{}x{}", rfb.width, rfb.height);
        rfb.close().await;
        return Err(Said::new(
            "bad_args",
            copy_text(
                "beScreens.wait.sizeMismatch",
                &[("want", &format!("{w}x{h}")), ("got", &got)],
            ),
        ));
    }
    let all = Region {
        x: 0,
        y: 0,
        width: rfb.width,
        height: rfb.height,
    };
    let got = bounded(within_ms, async {
        loop {
            if mean_diff(&rgb_of(&rfb.pixels, rfb.width, all), &want) <= tolerance {
                return Ok::<(), Said>(());
            }
            rfb.next_change().await?;
        }
    })
    .await;
    let out = match got {
        Some(r) => r.map(|()| Waited::Met),
        None => Ok(Waited::TimedOut),
    };
    rfb.close().await;
    out
}

#[expect(
    clippy::disallowed_methods,
    reason = "等的期限与「多久没更新算不再变」是入参给的毫秒数（有界等待，不是节拍）"
)]
fn millis(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

/// 期限内跑完 ⇒ `Some`；到期 ⇒ `None`。
async fn bounded<T>(within_ms: u64, f: impl std::future::Future<Output = T>) -> Option<T> {
    tokio_timeout(millis(within_ms.min(WAIT_MAX_MS)), f)
        .await
        .ok()
}

#[expect(
    clippy::disallowed_methods,
    reason = "等画面的有界等待（期限由入参给，到了就止）"
)]
async fn tokio_timeout<T>(d: Duration, f: impl std::future::Future<Output = T>) -> Result<T, ()> {
    tokio::time::timeout(d, f).await.map_err(|_| ())
}
