//! [`super`] 的判据 —— **一张图读一次、解一次**（预览 · 「看一眼」· 查看页共用那一份）。
//!
//! | 判据 | 钉的那一形 | 两侧异源在哪 |
//! |---|---|---|
//! | [`small_images_stay_as_they_are_and_big_ones_shrink_to_the_side`] | 小图原样；最长边过了 `side` ⇒ 等比缩到那么大，原图尺寸照记；不是图 ⇒ 那一句 | 期望手写 |
//! | [`too_many_pixels_says_so_instead_of_undecodable`] | 头上写着 30000 × 30000 的 png ⇒ 「像素过多」那一句，不是「无法解码」 | 文件头手拼（CRC 现算） |
//! | [`one_picture_is_read_once_for_every_place_that_shows_it`] | 两处要同一张 ⇒ 线上恰一条寻址本机后端的 `files-pull`、两处拿到同一张贴图 | 实得是合成后端那本账；字节是盘上真文件 |
//! | [`what_nobody_shows_any_more_is_dropped`] | `keep_only` 不留它 ⇒ 再看就没了；再要 ⇒ 再读一趟 | 读数是合成后端那本账 |
//! | [`a_picture_that_grows_past_the_cap_while_read_stops_and_says_so`] | 盘上那份比上限大（列表那时还小）⇒ 本机后端回 `too_large`，摆它那一句、不取段不解码 | 线上几条读的是那本账 |

use super::*;
use crate::find::testing::{wire_up, Declared, FakeBackend, Wired};

/// 判据看缓存用的那一件（生产那一份里没有它；本模块挂在 `picture` 底下，读得到私有字段）。
impl Pictures {
    /// 一张都没留着。
    pub(crate) fn is_empty(&self) -> bool {
        self.slots.lock().unwrap().is_empty()
    }
}

fn png(w: u32, h: u32) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_fn(w, h, |x, y| {
        image::Rgba([
            (x.wrapping_mul(2654435761) ^ y.wrapping_mul(40503)) as u8,
            (y.wrapping_mul(2246822519) ^ x.wrapping_mul(3266489917)).rotate_left(7) as u8,
            ((x ^ y).wrapping_mul(668265263) >> 11) as u8,
            255,
        ])
    })
    .write_to(&mut buf, image::ImageFormat::Png)
    .unwrap();
    buf.into_inner()
}

#[test]
fn small_images_stay_as_they_are_and_big_ones_shrink_to_the_side() {
    let (img, native) = decode(&png(3, 2), 8192).unwrap();
    assert_eq!((img.size, native), ([3, 2], [3, 2]));
    let (img, native) = decode(&png(100, 10), 40).unwrap();
    assert_eq!(img.size, [40, 4], "最长边没缩到 side");
    assert_eq!(native, [100, 10], "原图尺寸没照记");
    assert_eq!(
        decode(b"not an image", 8192).err().as_deref(),
        Some(copy_text("rsFilewinPicture.decode.undecodable", &[]).as_str())
    );
}

/// 只有签名 ＋ IHDR 的 png（宽高照给，CRC 现算）：解码器在分配之前就按内存那道闸判。
fn png_header(w: u32, h: u32) -> Vec<u8> {
    fn crc(bytes: &[u8]) -> u32 {
        let mut c = 0xffff_ffffu32;
        for &b in bytes {
            c ^= b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 {
                    0xedb8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
            }
        }
        !c
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = b"IHDR".to_vec();
    chunk.extend_from_slice(&w.to_be_bytes());
    chunk.extend_from_slice(&h.to_be_bytes());
    chunk.extend_from_slice(&[8, 6, 0, 0, 0]);
    out.extend_from_slice(&13u32.to_be_bytes());
    out.extend_from_slice(&chunk);
    out.extend_from_slice(&crc(&chunk).to_be_bytes());
    // 一个空的 IDAT：解码器读到它才算读完了文件头。
    out.extend_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(b"IDAT");
    out.extend_from_slice(&crc(b"IDAT").to_be_bytes());
    out
}

#[test]
fn too_many_pixels_says_so_instead_of_undecodable() {
    let said = decode(&png_header(30000, 30000), 8192).err().unwrap();
    assert_eq!(
        said,
        copy_text("rsFilewinPicture.decode.tooManyPixels", &[]),
        "过闸的大图说成了别的"
    );
}

async fn rig(tag: &str, bytes: &[u8]) -> (Wired, std::path::PathBuf, PicKey) {
    let dir = std::env::temp_dir().join(format!("ccm-fw-pic-{tag}-{}", std::process::id()));
    crate::find::testing::synth_fs::remove_all(&dir);
    crate::find::testing::synth_fs::mkdir_all(&dir);
    let file = dir.join("a.png");
    crate::find::testing::synth_fs::write(&file, bytes);
    let wired = wire_up(
        tag,
        FakeBackend::new(&[PULL, PULL_PART], Declared::default()),
    )
    .await;
    let key = PicKey {
        path: file.to_string_lossy().to_string(),
        size: bytes.len() as u64,
        mtime: Some(1),
    };
    (wired, dir, key)
}

fn load_of(wired: &Wired, key: &PicKey, cap: u64) -> Load {
    Load {
        rt: tokio::runtime::Handle::current(),
        line: wired.line.clone(),
        origin: crate::source::Origin::named(wired.origin.clone()),
        wire: cmd_wire::files::WirePath::from(key.path.as_str()),
        cap,
        side: 8192,
        ctx: None,
    }
}

/// 拉一份 · 取一段那两条（照线上类型读名字，不另记一份）。
const PULL: &str = <cmd_wire::files::FilesPullReq as cmd_wire::Call>::NAME;
const PULL_PART: &str = <cmd_wire::files::FilesPullPartReq as cmd_wire::Call>::NAME;

/// 线上 `files-pull` 几条（每条都得寻址本机后端，拉的是那台的那一份）。
fn first_reads(wired: &Wired) -> usize {
    let log = wired.log.lock().unwrap();
    let pulls: Vec<_> = log.iter().filter(|r| r["cmd"] == PULL).collect();
    for r in &pulls {
        assert_eq!(r["at"], cmd_wire::LOCAL, "拉图没寻址本机后端：{r}");
        assert_eq!(
            r["args"]["machine"],
            serde_json::json!(wired.origin),
            "拉的不是那台：{r}"
        );
    }
    pulls.len()
}

/// 线上取段几条。
fn part_reads(wired: &Wired) -> usize {
    wired
        .log
        .lock()
        .unwrap()
        .iter()
        .filter(|r| r["cmd"] == PULL_PART)
        .count()
}

async fn settle(p: &Pictures, key: &PicKey, ctx: &egui::Context) -> Look {
    for _ in guard_core::wall::rounds() {
        match p.look(key, Some(ctx)) {
            Some(Look::Reading { .. }) | None => {}
            Some(l) => return l,
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    panic!("到兜底上限图还没读完");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn one_picture_is_read_once_for_every_place_that_shows_it() {
    // 1200 × 800 的噪点 png：过一段（一段 2 MiB），取回来要拼。
    let bytes = png(1200, 800);
    assert!(
        bytes.len() > cmd_wire::files::RELAY_PART,
        "量具：图太小，只有一段"
    );
    let (wired, dir, key) = rig("fw-pic-once", &bytes).await;
    let ctx = egui::Context::default();
    let pics = Pictures::default();
    // 预览要它、查看页也要它（同一把钥匙）。
    assert!(
        pics.load(&key, load_of(&wired, &key, 1 << 30)),
        "第一处要却没读"
    );
    assert!(
        !pics.load(&key, load_of(&wired, &key, 1 << 30)),
        "第二处要又起了一趟"
    );
    let a = match settle(&pics, &key, &ctx).await {
        Look::Ready(p) => p,
        other => panic!("没读成：{other:?}"),
    };
    let b = match pics.look(&key, Some(&ctx)) {
        Some(Look::Ready(p)) => p,
        other => panic!("第二处没拿到：{other:?}"),
    };
    assert_eq!(a.tex.id(), b.tex.id(), "两处拿到的不是同一张贴图");
    assert_eq!(a.native, [1200, 800]);
    assert_eq!(first_reads(&wired), 1, "同一张图从头读了不止一趟");
    assert_eq!(
        part_reads(&wired),
        bytes.len().div_ceil(cmd_wire::files::RELAY_PART),
        "段没逐段取齐"
    );
    crate::find::testing::synth_fs::remove_all(dir);
}

/// 🔴 **拉图那一问等多久按上限的字节给**：本机后端在这一问里把整份从那台拉齐 ⇒ 期限 ＝ 一问的期限 ＋ 按
/// `RELAY_FLOOR_BPS` 搬完上限那么多字节要的秒数。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_pull_waits_by_the_bytes_of_its_cap() {
    let (wired, dir, key) = rig("fw-pic-budget", &png(16, 16)).await;
    let ctx = egui::Context::default();
    let pics = Pictures::default();
    let cap: u64 = 32 << 20;
    assert!(pics.load(&key, load_of(&wired, &key, cap)));
    assert!(matches!(settle(&pics, &key, &ctx).await, Look::Ready(_)));
    let left = wired
        .lefts
        .lock()
        .unwrap()
        .iter()
        .find(|(cmd, _)| cmd == PULL)
        .map(|(_, l)| *l)
        .expect("没有拉那一问");
    let floor = std::time::Duration::from_secs(cap.div_ceil(cmd_wire::files::RELAY_FLOOR_BPS));
    assert!(
        left > crate::writeops::WRITE_BUDGET + floor / 2,
        "拉那一问到时只剩 {left:?}：没按上限 {cap} 字节给期限"
    );
    crate::find::testing::synth_fs::remove_all(dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_nobody_shows_any_more_is_dropped() {
    let (wired, dir, key) = rig("fw-pic-drop", &png(8, 8)).await;
    let ctx = egui::Context::default();
    let pics = Pictures::default();
    pics.load(&key, load_of(&wired, &key, 1 << 30));
    assert!(matches!(settle(&pics, &key, &ctx).await, Look::Ready(_)));
    pics.keep_only(&[key.clone()].into_iter().collect());
    assert!(pics.look(&key, None).is_some(), "还在摆着的被扔了");
    pics.keep_only(&Default::default());
    assert!(pics.look(&key, None).is_none(), "没人摆的还留着");
    assert!(
        pics.load(&key, load_of(&wired, &key, 1 << 30)),
        "扔了之后再要没读"
    );
    assert!(matches!(settle(&pics, &key, &ctx).await, Look::Ready(_)));
    assert_eq!(first_reads(&wired), 2);
    crate::find::testing::synth_fs::remove_all(dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_picture_that_grows_past_the_cap_while_read_stops_and_says_so() {
    let bytes = png(600, 400);
    let (wired, dir, mut key) = rig("fw-pic-grew", &bytes).await;
    key.size = 10; // 列表那时还小。
    let cap = bytes.len() as u64 - 1;
    let ctx = egui::Context::default();
    let pics = Pictures::default();
    pics.load(&key, load_of(&wired, &key, cap));
    let said = match settle(&pics, &key, &ctx).await {
        Look::Failed(s) => s,
        other => panic!("超了上限还在显示：{other:?}"),
    };
    assert_eq!(
        said,
        copy_text(
            "rsFilewinPicture.read.grew",
            &[("limit", &copy_core::size_text(cap))]
        )
    );
    assert_eq!(part_reads(&wired), 0, "过了上限还在取段");
    crate::find::testing::synth_fs::remove_all(dir);
}
