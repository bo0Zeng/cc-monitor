//! 模板：点击处周围裁一小块存下，回放时在整屏画面里找它（先缩小粗找，再原尺寸细找）。

use copy_core::copy_text;
use copy_core::said::Said;

/// 模板的边长（像素）。
pub const SIDE: i32 = 48;
/// 各通道方差都低于它 ⇒ 太平，不存。
const FLAT_VAR: f64 = 25.0;
/// 逐像素各通道差的平均不超过它算像。
const LIKE: f64 = 12.0;
/// 离开最像那一处这么远还有像的 ⇒ 不止一个。
const APART: i32 = 24;
/// 粗找缩小的倍数。
const COARSE: i32 = 4;

/// 一张 RGB 画面。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Frame {
    pub w: i32,
    pub h: i32,
    pub rgb: Vec<u8>,
}

impl Frame {
    /// RFB 客户端那一份像素（BGRA）。
    pub fn from_bgra(bgra: &[u8], w: u16, h: u16) -> Frame {
        let mut rgb = Vec::with_capacity(usize::from(w) * usize::from(h) * 3);
        for p in bgra.chunks(4).take(usize::from(w) * usize::from(h)) {
            if p.len() == 4 {
                rgb.extend_from_slice(&[p[2], p[1], p[0]]);
            }
        }
        Frame {
            w: i32::from(w),
            h: i32::from(h),
            rgb,
        }
    }

    fn px(&self, x: i32, y: i32) -> &[u8] {
        let at = ((y * self.w + x) * 3) as usize;
        self.rgb.get(at..at + 3).unwrap_or(&[0, 0, 0])
    }

    /// 裁一块（收进画面里）。
    pub fn crop(&self, x: i32, y: i32, w: i32, h: i32) -> Frame {
        let x0 = x.clamp(0, (self.w - 1).max(0));
        let y0 = y.clamp(0, (self.h - 1).max(0));
        let w = w.min(self.w - x0).max(0);
        let h = h.min(self.h - y0).max(0);
        let mut rgb = Vec::with_capacity((w * h * 3) as usize);
        for yy in y0..y0 + h {
            for xx in x0..x0 + w {
                rgb.extend_from_slice(self.px(xx, yy));
            }
        }
        Frame { w, h, rgb }
    }

    /// 缩小 `k` 倍（取每块左上那一点）。
    fn shrink(&self, k: i32) -> Frame {
        let (w, h) = (self.w / k, self.h / k);
        let mut rgb = Vec::with_capacity((w * h * 3) as usize);
        for y in 0..h {
            for x in 0..w {
                rgb.extend_from_slice(self.px(x * k, y * k));
            }
        }
        Frame { w, h, rgb }
    }

    /// 太平：各通道方差都低于线。
    pub fn flat(&self) -> bool {
        let n = (self.w * self.h) as f64;
        if n == 0.0 {
            return true;
        }
        (0..3).all(|c| {
            let vals = self.rgb.iter().skip(c).step_by(3).map(|v| f64::from(*v));
            let mean = vals.clone().sum::<f64>() / n;
            let var = vals.map(|v| (v - mean) * (v - mean)).sum::<f64>() / n;
            var < FLAT_VAR
        })
    }
}

/// 点击处周围的模板：贴屏边裁；太平的不存（`None`）。
pub fn around(frame: &Frame, x: i32, y: i32) -> Option<Frame> {
    let x0 = (x - SIDE / 2).clamp(0, (frame.w - SIDE).max(0));
    let y0 = (y - SIDE / 2).clamp(0, (frame.h - SIDE).max(0));
    let t = frame.crop(x0, y0, SIDE, SIDE);
    (!t.flat() && t.w > 0 && t.h > 0).then_some(t)
}

/// 在画面里找的结果：恰好一处（模板中心）· 不止一处 · 没有。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    One(i32, i32),
    Many,
    None,
}

/// 平均差（`tpl` 放在 `at` 处）；超过 `cut` 就提早收。
fn diff_at(frame: &Frame, tpl: &Frame, ax: i32, ay: i32, cut: f64) -> f64 {
    let total = (tpl.w * tpl.h * 3) as f64;
    let limit = (cut * total) as u64;
    let mut sum: u64 = 0;
    for y in 0..tpl.h {
        for x in 0..tpl.w {
            let a = frame.px(ax + x, ay + y);
            let b = tpl.px(x, y);
            sum += a
                .iter()
                .zip(b)
                .map(|(p, q)| u64::from(p.abs_diff(*q)))
                .sum::<u64>();
        }
        if sum > limit {
            return f64::INFINITY;
        }
    }
    sum as f64 / total
}

/// 找模板：先缩小粗找出候选，再在原尺寸上各候选周围细找。
pub fn find(frame: &Frame, tpl: &Frame) -> Found {
    if tpl.w <= 0 || tpl.h <= 0 || tpl.w > frame.w || tpl.h > frame.h {
        return Found::None;
    }
    let (sf, st) = (frame.shrink(COARSE), tpl.shrink(COARSE));
    let mut coarse: Vec<(i32, i32)> = Vec::new();
    if st.w > 0 && st.h > 0 {
        for y in 0..=(sf.h - st.h) {
            for x in 0..=(sf.w - st.w) {
                // 粗找放宽一些：缩小取点有误差。
                if diff_at(&sf, &st, x, y, LIKE * 2.0) <= LIKE * 2.0 {
                    coarse.push((x * COARSE, y * COARSE));
                }
            }
        }
    }
    let mut hits: Vec<(f64, i32, i32)> = Vec::new();
    for (cx, cy) in coarse {
        for y in (cy - COARSE).max(0)..=(cy + COARSE).min(frame.h - tpl.h) {
            for x in (cx - COARSE).max(0)..=(cx + COARSE).min(frame.w - tpl.w) {
                let d = diff_at(frame, tpl, x, y, LIKE);
                if d <= LIKE {
                    hits.push((d, x, y));
                }
            }
        }
    }
    hits.sort_by(|a, b| a.0.total_cmp(&b.0));
    let Some(&(_, bx, by)) = hits.first() else {
        return Found::None;
    };
    if hits
        .iter()
        .any(|&(_, x, y)| (x - bx).abs() > APART || (y - by).abs() > APART)
    {
        return Found::Many;
    }
    Found::One(bx + tpl.w / 2, by + tpl.h / 2)
}

/// 编成 PNG。
pub fn encode(f: &Frame) -> Result<Vec<u8>, Said> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, f.w.max(0) as u32, f.h.max(0) as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc
            .write_header()
            .map_err(|e| Said::with_raw(copy_text("beScreens.shot.encode", &[]), e))?;
        w.write_image_data(&f.rgb)
            .map_err(|e| Said::with_raw(copy_text("beScreens.shot.encode", &[]), e))?;
    }
    Ok(out)
}

/// 读一张 PNG 成 RGB。
pub fn decode(bytes: &[u8]) -> Result<Frame, Said> {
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
    Ok(Frame {
        w: info.width as i32,
        h: info.height as i32,
        rgb,
    })
}
