//! 判据共用的假 adb：临时目录里一份 sh。把收到的参数一行一个写进 `args`；目录里有 `nap` 就先睡那么多秒，
//! 有 `out` 吐到标准输出，有 `err` 吐到标准错误，有 `rc` 照它退（没有退 0）。不要真设备，哪台都跑。

use crate::home::Android;
use std::path::{Path, PathBuf};

/// 假 adb 登记的序列号。
pub const SERIAL: &str = "emulator-5560";

/// 在测试的临时目录 `adb-<tag>`（清空重建）起一份假 adb：交回那个目录与指它的那一份登记。
pub fn make(tag: &str) -> (PathBuf, Android) {
    let dir = test_home::scratch(&format!("adb-{tag}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let d = dir.display();
    let script = format!(
        "#!/bin/sh\n\
         printf '%s\\n' \"$@\" > '{d}/args'\n\
         [ -f '{d}/nap' ] && sleep \"$(cat '{d}/nap')\"\n\
         [ -f '{d}/out' ] && cat '{d}/out'\n\
         [ -f '{d}/err' ] && cat '{d}/err' >&2\n\
         [ -f '{d}/rc' ] && exit \"$(cat '{d}/rc')\"\n\
         exit 0\n"
    );
    let adb = dir.join("adb");
    test_home::write_exe(&adb, &script);
    (
        dir,
        Android {
            adb: adb.display().to_string(),
            serial: SERIAL.into(),
        },
    )
}

/// 这一趟收到的参数（没被调过 ⇒ `None`）。
pub fn heard(dir: &Path) -> Option<Vec<String>> {
    let s = std::fs::read_to_string(dir.join("args")).ok()?;
    Some(s.lines().map(str::to_string).collect())
}

#[test]
fn the_fake_records_its_args_and_plays_back_out_err_and_rc() {
    let (dir, a) = make("self");
    assert_eq!(heard(&dir), None, "还没被调过");
    std::fs::write(dir.join("out"), "o").unwrap();
    std::fs::write(dir.join("err"), "e").unwrap();
    std::fs::write(dir.join("rc"), "3").unwrap();
    let got = std::process::Command::new(&a.adb)
        .args(["-s", SERIAL, "shell", "a b"])
        .output()
        .unwrap();
    assert_eq!(got.status.code(), Some(3));
    assert_eq!((&got.stdout[..], &got.stderr[..]), (&b"o"[..], &b"e"[..]));
    assert_eq!(
        heard(&dir),
        Some(vec![
            "-s".into(),
            SERIAL.into(),
            "shell".into(),
            "a b".into()
        ])
    );
}
