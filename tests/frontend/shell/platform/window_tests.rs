//! WebView2 resize 过渡补丁：什么时候跳过、什么时候不动。
//!
//! 本族判 `platform/window.rs::nudge_should_skip` 与 `platform/window.rs::pack_nudge_state`：尺寸与全屏态都同上次 ⇒ 跳过，第一次永不跳过，
//! 全屏位把内尺寸相同的两态分开，宽高两个位域互不串位；`platform/window.rs::resize_is_minimize`：只有宽高都为 0 才当最小化（不补、不动）。

use super::{nudge_should_skip, pack_nudge_state, resize_is_minimize};

#[test]
fn same_size_same_state_skips() {
    let a = pack_nudge_state(2560, 1400, false);
    assert!(nudge_should_skip(a, pack_nudge_state(2560, 1400, false)));
}

#[test]
fn first_nudge_never_skips() {
    assert!(!nudge_should_skip(0, pack_nudge_state(800, 600, false)));
}

#[test]
fn size_change_runs() {
    let a = pack_nudge_state(2560, 1400, false);
    assert!(!nudge_should_skip(a, pack_nudge_state(2560, 1399, false)));
    assert!(!nudge_should_skip(a, pack_nudge_state(2559, 1400, false)));
}

#[test]
fn fullscreen_bit_distinguishes_same_inner_size() {
    // F11 无边框全屏与 maximize 在自动隐藏任务栏下 inner 尺寸可能相同——
    // 全屏态翻转必须照跑三板斧（#4095 高危过渡）
    let maxed = pack_nudge_state(2560, 1440, false);
    let fs = pack_nudge_state(2560, 1440, true);
    assert_ne!(maxed, fs);
    assert!(!nudge_should_skip(maxed, fs));
    assert!(!nudge_should_skip(fs, maxed));
}

#[test]
fn pack_no_collision_between_dimensions() {
    // w/h 位域独立：宽高互换、进位不串位
    assert_ne!(pack_nudge_state(1, 2, false), pack_nudge_state(2, 1, false));
    assert_ne!(
        pack_nudge_state(0x10000, 0, false),
        pack_nudge_state(0, 0x10000, false)
    );
}

/// 最小化（tao 发 Resized(0,0)）⇒ 一律不动：不补、不 bump、上次补完的打包值不动；只一边为 0 的不当最小化。
#[test]
fn a_minimize_resize_is_left_alone() {
    assert!(resize_is_minimize(0, 0));
    assert!(!resize_is_minimize(0, 1400));
    assert!(!resize_is_minimize(2560, 0));
    assert!(!resize_is_minimize(2560, 1400));
}
