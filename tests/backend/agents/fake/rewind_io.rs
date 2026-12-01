//! 假 agent 的终端（`agents::fake::rewind::FakeTerm`）接上控制面回退那一串的口子（[`RewindIo`]）：
//! 口子住控制面、终端住适配层 ⇒ 这一半挂在 `control/sessions/launch/rewind.rs` 底下（控制面拆成包时跟着走）。

use crate::agents::fake::rewind::FakeTerm;
use crate::common::said::Said;
use crate::control::sessions::launch::rewind::{RewindIo, ScreenLine, UserLine};
use crate::control::sessions::terminals::screen_drive::Patience;
use crate::control::sessions::terminals::terminals_wire::{Sent, SentResult};

fn delivered() -> Sent {
    crate::control::sessions::terminals::input_reply(SentResult::Delivered, None, None)
}

impl RewindIo for FakeTerm {
    fn patience(&self, redraws: usize) -> Patience {
        Patience::Redraws(redraws)
    }
    fn screen(&mut self) -> Result<Vec<ScreenLine>, Said> {
        Ok(self.drawn())
    }
    fn press(&mut self, key: &str) -> Result<Sent, Said> {
        self.key(key);
        Ok(delivered())
    }
    fn redrawn(&mut self) -> bool {
        self.redraw()
    }
    fn pause(&mut self, _ms: u64) {}
    fn say(&mut self, text: &str) -> Result<Sent, Said> {
        self.type_in(text);
        Ok(delivered())
    }
    fn lines(&mut self) -> Result<Vec<UserLine>, Said> {
        Ok(self
            .said
            .iter()
            .map(|l| UserLine {
                uuid: l.uuid.clone(),
                text: l.text.clone(),
            })
            .collect())
    }
}
