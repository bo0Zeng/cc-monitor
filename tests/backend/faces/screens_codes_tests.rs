//! `screen-*` · `android-*` 的码表：别台那一支交上来的失败经 `of` 投到线上，认不得的机器名照 `unknown_machine` 交（不落兜底的 `failed`）。
use super::*;

fn wire<E: Codes>(fallback: fn(Said) -> E) -> Option<String> {
    let lower = Said::new(cmd_wire::failed::UNKNOWN_MACHINE, "no machine `nope`");
    of(fallback)(lower).into_said().code
}

#[test]
fn an_unknown_machine_reaches_the_wire_as_unknown_machine_on_every_screen_command() {
    let want = Some(cmd_wire::failed::UNKNOWN_MACHINE.to_string());
    for (cmd, got) in [
        ("screen-open", wire(ScreenOpenErr::Failed)),
        (
            "screen-close · list · launch · look",
            wire(ScreenErr::Failed),
        ),
        ("screen-act", wire(ScreenActErr::Failed)),
        ("screen-hands", wire(ScreenHandsErr::Failed)),
        ("screen-replay", wire(ScreenReplayErr::Failed)),
        ("screen-wait", wire(ScreenWaitErr::Failed)),
        ("screen-shot", wire(ScreenShotErr::Failed)),
        ("android-*", wire(AndroidErr::Failed)),
    ] {
        assert_eq!(got, want, "{cmd}：认不得的机器名在线上落成了别的码");
    }
}
