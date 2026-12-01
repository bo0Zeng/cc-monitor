//! 收场的唯一入口：照级依次做，每一级含前面各级。触发判到的、外面叫的（调度端 · 常驻后端经插件接口叫停 / 清）都走这里。
//! 怎么停 · 怎么退 · 清什么由接的一方实现 [`Hands`]；`refuse` 不在这里（起新活那一下问 `Watch::refuses`）。

use crate::trigger::{Fired, Kind, Level};

/// 为什么收场。
#[derive(Debug, Clone, PartialEq)]
pub struct Why {
    pub level: Level,
    /// 触发判到的那一种；外面叫的 ⇒ None
    pub kind: Option<Kind>,
    /// 说成一句（记日志 · 报给对面）
    pub text: String,
}

impl Why {
    /// 触发判到的；`text` 是用的一方照 `f` 造的那一句。
    pub fn fired(f: &Fired, text: String) -> Why {
        Why {
            level: f.level,
            kind: Some(f.trigger.kind),
            text,
        }
    }

    /// 外面叫的（调度端 · 插件接口）。
    pub fn asked(level: Level, text: impl Into<String>) -> Why {
        Why {
            level,
            kind: None,
            text: text.into(),
        }
    }
}

/// 接的一方的手：各级具体怎么做。
pub trait Hands {
    /// 停手上最新的一份（`shed`）。
    fn shed(&mut self, why: &Why);
    /// 停全部、退（`exit` 及以上）：通常只记下「要退」，由接的一方的循环收尾。
    fn exit(&mut self, why: &Why);
    /// 清产物（`clear`）。
    fn clear(&mut self, why: &Why);
    /// 清根（`wipe`）。
    fn wipe(&mut self, why: &Why);
}

/// 照 `why.level` 做到那一级：`shed` ⇒ shed；`exit` ⇒ exit；`clear` ⇒ exit · clear；`wipe` ⇒ exit · wipe（清根含清产物）。
pub fn wind_down(why: &Why, hands: &mut impl Hands) {
    match why.level {
        Level::Refuse => {}
        Level::Shed => hands.shed(why),
        Level::Exit => hands.exit(why),
        Level::Clear => {
            hands.exit(why);
            hands.clear(why);
        }
        Level::Wipe => {
            hands.exit(why);
            hands.wipe(why);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Log(Vec<&'static str>);
    impl Hands for Log {
        fn shed(&mut self, _: &Why) {
            self.0.push("shed")
        }
        fn exit(&mut self, _: &Why) {
            self.0.push("exit")
        }
        fn clear(&mut self, _: &Why) {
            self.0.push("clear")
        }
        fn wipe(&mut self, _: &Why) {
            self.0.push("wipe")
        }
    }

    #[test]
    fn each_level_does_its_steps_in_order() {
        for (level, want) in [
            (Level::Refuse, vec![]),
            (Level::Shed, vec!["shed"]),
            (Level::Exit, vec!["exit"]),
            (Level::Clear, vec!["exit", "clear"]),
            (Level::Wipe, vec!["exit", "wipe"]),
        ] {
            let mut l = Log::default();
            wind_down(&Why::asked(level, "外面叫的"), &mut l);
            assert_eq!(l.0, want, "{level:?}");
        }
    }
}
