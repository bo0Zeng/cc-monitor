//! 待发的状态机：两端（桌面原先的 `outbox.ts` · 手机 `ChatOutbox.kt` · `PendingResend.kt`）原有判据里「怎么判」的情形逐条对上（桌面那一份如今由本机后端那张待发桌子调这里），
//! 对照表在设计图「待发状态机的判据」那一节。码与寿命照契约生成的常量取，不另写字面。

use super::*;
use cmd_wire::sessions::launch::rewind::{RewindHow, RewindWhen};
use cmd_wire::sessions::record::queue::{QueueItem, QueueState};

const NOW: i64 = 1_800_000_000_000;

fn line(id: &str) -> Line {
    Line {
        id: id.into(),
        sid: "s1".into(),
        text: "你好".into(),
        born_ms: Some(NOW),
        handed: true,
        ..Line::default()
    }
}

fn edit(id: &str, to: &str) -> Line {
    Line {
        rewind: Some(rw(to)),
        ..line(id)
    }
}

fn rw(to: &str) -> Rewind {
    Rewind {
        to: to.into(),
        how: RewindHow::Conversation,
        when: RewindWhen::Now,
    }
}

const IDLE: Live = Live {
    flying: false,
    asking: false,
};
const FLYING: Live = Live {
    flying: true,
    asking: false,
};
const ASKING: Live = Live {
    flying: false,
    asking: true,
};

fn item(id: &str, said: &str) -> QueueItem {
    QueueItem {
        seq: Some(1),
        id: id.into(),
        end: "monitor".into(),
        text: "你好".into(),
        attachments: vec![],
        rewind: None,
        state: QueueState::Queued,
        said: said.into(),
    }
}

fn list(items: Vec<QueueItem>, sent: &[&str]) -> QueueList {
    QueueList {
        items,
        sent: sent.iter().map(|s| s.to_string()).collect(),
    }
}

const DOWN: Down<'static> = Down {
    held_said: "那台离线 · 连上后补交",
    withdraw_held: "那台离线 · 连上后接着撤",
};

// ── 投一句的结局 ──

#[test]
fn receipt_is_receipt() {
    assert_eq!(
        put_try(PutReply::Receipt {
            said: "排队 · 1 条"
        }),
        PutTry::Receipt {
            said: "排队 · 1 条".into()
        }
    );
}

#[test]
fn no_receipt_codes_and_no_answer_keep_it_waiting() {
    for code in PUT_NO_RECEIPT {
        assert_eq!(
            put_try(PutReply::Code {
                code,
                said: "那台那一句"
            }),
            PutTry::NoReceipt {
                said: "那台那一句".into()
            },
            "{code}"
        );
    }
    assert_eq!(
        put_try(PutReply::NoAnswer {
            said: "那一问超时（夹具）"
        }),
        PutTry::NoReceipt {
            said: "那一问超时（夹具）".into()
        }
    );
}

#[test]
fn unreadable_reply_is_no_receipt() {
    // 回包读不出（不是回执的形、也没有码）由宿主交成「没答复」，带它那一句。
    assert_eq!(
        put_try(PutReply::NoAnswer {
            said: "回包读不出"
        }),
        PutTry::NoReceipt {
            said: "回包读不出".into()
        }
    );
    assert_eq!(
        put_try(PutReply::NoAnswer { said: "x" }).end(),
        Some(PutEnd::NoReceipt { said: "x".into() })
    );
}

#[test]
fn other_codes_are_the_machines_refusal() {
    for code in ["full", "too_long", "gone", "no_such_session"] {
        assert!(!PUT_NO_RECEIPT.contains(&code) && !PUT_READ_LIST.contains(&code));
        assert_eq!(
            put_try(PutReply::Code {
                code,
                said: "队满了"
            }),
            PutTry::Refused {
                said: "队满了".into()
            },
            "{code}"
        );
    }
}

#[test]
fn cut_reads_the_list() {
    for code in PUT_READ_LIST {
        let t = put_try(PutReply::Code { code, said: "x" });
        assert_eq!(t, PutTry::Cut);
        assert_eq!(t.end(), None, "cut 不是结局，要读名单");
    }
    assert_eq!(
        put_try(PutReply::Code {
            code: "full",
            said: "队满了"
        })
        .end(),
        Some(PutEnd::Refused {
            said: "队满了".into()
        })
    );
}

#[test]
fn after_cut_sent_is_sent() {
    assert_eq!(after_cut(Ok(&list(vec![], &["a"])), "a"), PutEnd::Sent);
}

#[test]
fn after_cut_queued_is_receipt_with_the_items_said() {
    assert_eq!(
        after_cut(
            Ok(&list(vec![item("b", "x"), item("a", "排队 · 2 条")], &[])),
            "a"
        ),
        PutEnd::Receipt {
            said: "排队 · 2 条".into()
        }
    );
}

#[test]
fn after_cut_absent_is_unclear() {
    assert_eq!(
        after_cut(Ok(&list(vec![item("b", "x")], &["c"])), "a"),
        PutEnd::Unclear
    );
}

#[test]
fn after_cut_unreadable_is_no_receipt() {
    assert_eq!(
        after_cut(Err("读不成"), "a"),
        PutEnd::NoReceipt {
            said: "读不成".into()
        }
    );
}

#[test]
fn settle_receipt_lands_it() {
    assert_eq!(
        settle(Where::Here, PutEnd::Receipt { said: "r".into() }),
        Settle::Land { said: "r".into() }
    );
    assert_eq!(settle(Where::Here, PutEnd::Sent), Settle::Sent);
}

#[test]
fn settle_sent_leaves_without_landing() {
    // 已送进：离开待发，不进回执先到那一串（名单已有它）。
    assert_eq!(settle(Where::Here, PutEnd::Sent), Settle::Sent);
    assert_ne!(
        settle(Where::Here, PutEnd::Sent),
        Settle::Land {
            said: String::new()
        }
    );
}

#[test]
fn settle_refused_keeps_the_machines_said() {
    assert_eq!(
        settle(
            Where::Here,
            PutEnd::Refused {
                said: "队满了".into()
            }
        ),
        Settle::Refuse {
            said: "队满了".into()
        }
    );
}

#[test]
fn settle_no_receipt_keeps_it() {
    assert_eq!(
        settle(
            Where::Here,
            PutEnd::NoReceipt {
                said: "那一问超时（夹具）".into()
            }
        ),
        Settle::Keep {
            said: "那一问超时（夹具）".into()
        }
    );
}

#[test]
fn settle_unclear_marks_unclear_not_refused() {
    assert_eq!(settle(Where::Here, PutEnd::Unclear), Settle::Unclear);
}

fn ends() -> Vec<PutEnd> {
    vec![
        PutEnd::Receipt { said: "r".into() },
        PutEnd::Sent,
        PutEnd::NoReceipt { said: "x".into() },
        PutEnd::Refused { said: "x".into() },
        PutEnd::Unclear,
    ]
}

#[test]
fn settle_after_went_in_is_a_receipt_whatever_came_back() {
    // 在飞时名单说已送：那一问回来不论带回什么，都当送进去了，结局已在名单那一下叫过。
    for end in ends() {
        assert_eq!(
            settle(Where::WentIn, end.clone()),
            Settle::Gone {
                receipt: true,
                announce: false
            },
            "{end:?}"
        );
    }
}

#[test]
fn settle_after_recalled_is_never_a_receipt() {
    // 在飞时撤成了（字已回框）：回执晚到也不记、不叫。
    for end in ends() {
        assert_eq!(
            settle(Where::Recalled, end.clone()),
            Settle::Gone {
                receipt: false,
                announce: false
            },
            "{end:?}"
        );
    }
}

#[test]
fn settle_after_local_drop_still_tells_what_came_back() {
    // 首问撤没答复、本地拿掉了：待发不动，这一问带回的结局照常交出去（没回执不交）。
    let got: Vec<Settle> = ends()
        .into_iter()
        .map(|e| settle(Where::Dropped, e))
        .collect();
    assert_eq!(
        got,
        vec![
            Settle::Gone {
                receipt: true,
                announce: true
            },
            Settle::Gone {
                receipt: true,
                announce: true
            },
            Settle::Gone {
                receipt: false,
                announce: false
            },
            Settle::Gone {
                receipt: false,
                announce: true
            },
            Settle::Gone {
                receipt: false,
                announce: true
            },
        ]
    );
}

// ── 名单的 sent ──

#[test]
fn went_in_takes_the_sent_ones() {
    let ls = [line("a"), line("b"), line("c")];
    assert_eq!(went_in(&ls, &["c".into(), "a".into()]), vec!["a", "c"]);
}

#[test]
fn went_in_ignores_unknown_ids() {
    assert!(went_in(&[line("a")], &["z".into()]).is_empty());
}

// ── 接上那一下 ──

#[test]
fn due_resends_waiting_ones() {
    assert_eq!(due(&line("a"), IDLE, NOW), Due::Resend);
    assert_eq!(
        due(&edit("e", "u1"), IDLE, NOW),
        Due::Resend,
        "编辑已发那一句同普通那一句"
    );
    let fresh = Line {
        born_ms: None,
        ..line("n")
    };
    assert_eq!(
        due(&fresh, IDLE, NOW + SEEN_KEEP_MS * 2),
        Due::Resend,
        "还没落盘的不算挂过寿命"
    );
}

#[test]
fn due_skips_refused() {
    let l = Line {
        refused: Some("队满了".into()),
        ..line("a")
    };
    assert_eq!(due(&l, IDLE, NOW), Due::Leave);
    let mig = Line {
        refused: Some(String::new()),
        ..line("a")
    };
    assert_eq!(due(&mig, IDLE, NOW), Due::Leave);
}

#[test]
fn due_skips_flying() {
    assert_eq!(due(&line("a"), FLYING, NOW), Due::Leave);
}

#[test]
fn due_skips_asking() {
    let l = Line {
        withdrawing: true,
        ..line("a")
    };
    assert_eq!(due(&l, ASKING, NOW), Due::Leave);
}

#[test]
fn due_asks_withdrawing_again_and_never_resends_them() {
    let l = Line {
        withdrawing: true,
        ..line("a")
    };
    assert_eq!(due(&l, IDLE, NOW), Due::AskWithdraw);
    let e = Line {
        withdrawing: true,
        ..edit("e", "u1")
    };
    assert_eq!(due(&e, IDLE, NOW), Due::AskWithdraw);
    let old = Line {
        withdrawing: true,
        born_ms: Some(NOW - SEEN_KEEP_MS),
        ..line("o")
    };
    assert_eq!(
        due(&old, IDLE, NOW),
        Due::AskWithdraw,
        "挂过寿命的撤着照样接着问"
    );
}

#[test]
fn expired_at_the_edge() {
    let l = line("a");
    assert!(expired(&l, NOW + SEEN_KEEP_MS), "挂满那一刻算挂过");
    assert!(!expired(&l, NOW + SEEN_KEEP_MS - 1), "差 1 毫秒不算");
}

#[test]
fn expired_needs_born() {
    let l = Line {
        born_ms: None,
        ..line("a")
    };
    assert!(!expired(&l, i64::MAX), "还没落盘不算");
    assert!(!expired(&l, 0));
}

#[test]
fn due_skips_expired() {
    assert_eq!(due(&line("a"), IDLE, NOW + SEEN_KEEP_MS), Due::Leave);
    assert_eq!(due(&line("a"), IDLE, NOW + SEEN_KEEP_MS - 1), Due::Resend);
}

#[test]
fn due_skips_unclear() {
    let l = Line {
        unclear: true,
        ..line("a")
    };
    assert_eq!(due(&l, IDLE, NOW), Due::Leave);
}

#[test]
fn due_asks_unclear_withdrawing_so_it_drops_locally() {
    let l = Line {
        unclear: true,
        withdrawing: true,
        ..line("a")
    };
    assert_eq!(due(&l, IDLE, NOW), Due::AskWithdraw);
    assert_eq!(
        withdraw_plan(&l, IDLE),
        WithdrawPlan::LostUnclear,
        "问那一下照说不清本地拿掉，不真去问那台"
    );
}

// ── 撤 ──

#[test]
fn withdraw_refused_is_back_without_asking() {
    let l = Line {
        refused: Some("队满了".into()),
        ..line("a")
    };
    assert_eq!(withdraw_plan(&l, IDLE), WithdrawPlan::Back);
    let both = Line {
        refused: Some("队满了".into()),
        withdrawing: true,
        ..line("a")
    };
    assert_eq!(
        withdraw_plan(&both, IDLE),
        WithdrawPlan::Back,
        "撤着时那一问回来说拒了：没进它的队"
    );
}

#[test]
fn withdraw_never_handed_is_back_without_asking() {
    let l = Line {
        handed: false,
        ..line("a")
    };
    assert_eq!(withdraw_plan(&l, IDLE), WithdrawPlan::Back);
}

#[test]
fn withdraw_opening_is_ignored() {
    let l = Line {
        opening: true,
        ..line("a")
    };
    assert_eq!(withdraw_plan(&l, IDLE), WithdrawPlan::Ignore);
}

#[test]
fn withdraw_while_asking_is_ignored() {
    let l = Line {
        withdrawing: true,
        ..line("a")
    };
    assert_eq!(withdraw_plan(&l, ASKING), WithdrawPlan::Ignore);
}

#[test]
fn withdraw_unclear_drops_locally_and_says_unclear() {
    let l = Line {
        unclear: true,
        ..line("a")
    };
    assert_eq!(withdraw_plan(&l, IDLE), WithdrawPlan::LostUnclear);
}

#[test]
fn withdraw_asks_and_says_whether_resumed() {
    assert_eq!(
        withdraw_plan(&line("a"), IDLE),
        WithdrawPlan::Ask { resumed: false }
    );
    assert_eq!(
        withdraw_plan(&line("a"), FLYING),
        WithdrawPlan::Ask { resumed: false },
        "在飞时也照样问"
    );
    let l = Line {
        withdrawing: true,
        ..line("a")
    };
    assert_eq!(withdraw_plan(&l, IDLE), WithdrawPlan::Ask { resumed: true });
}

fn cancelled(c: bool, said: &str) -> QueueCancelled {
    QueueCancelled {
        cancelled: c,
        said: said.into(),
        queue: list(vec![], &[]),
    }
}

#[test]
fn withdraw_end_cancelled_is_back() {
    assert_eq!(
        withdraw_end(false, Ok(&cancelled(true, ""))),
        WithdrawEnd::Back
    );
    assert_eq!(
        withdraw_end(true, Ok(&cancelled(true, ""))),
        WithdrawEnd::Back,
        "那台已记撤过 ⇒ 撤成了"
    );
}

#[test]
fn withdraw_end_not_cancelled_is_in() {
    for resumed in [false, true] {
        assert_eq!(
            withdraw_end(resumed, Ok(&cancelled(false, "那台说已送进（夹具）"))),
            WithdrawEnd::In {
                said: "那台说已送进（夹具）".into()
            }
        );
    }
}

#[test]
fn withdraw_end_first_ask_unanswered_drops() {
    assert_eq!(
        withdraw_end(false, Err("断着")),
        WithdrawEnd::Lost {
            said: "断着".into(),
            keep: false
        }
    );
}

#[test]
fn withdraw_end_resumed_unanswered_stays() {
    assert_eq!(
        withdraw_end(true, Err("断着")),
        WithdrawEnd::Lost {
            said: "断着".into(),
            keep: true
        }
    );
}

// ── 同一句再说 ──

#[test]
fn same_as_finds_waiting_or_refused_same_text() {
    let ls = [
        line("a"),
        Line {
            text: "别的".into(),
            ..line("b")
        },
    ];
    assert_eq!(
        same_as(&ls, "你好", None, NOW).map(|l| l.id.as_str()),
        Some("a")
    );
    let refused = [Line {
        refused: Some("队满了".into()),
        ..line("r")
    }];
    assert_eq!(
        same_as(&refused, "你好", None, NOW).map(|l| l.id.as_str()),
        Some("r"),
        "拒过的再说照原编号重交"
    );
    assert!(same_as(&ls, "没说过", None, NOW).is_none());
}

#[test]
fn same_as_skips_withdrawing_expired_unclear() {
    let ls = [
        Line {
            withdrawing: true,
            ..line("w")
        },
        Line {
            unclear: true,
            ..line("u")
        },
        Line {
            born_ms: Some(NOW - SEEN_KEEP_MS),
            ..line("o")
        },
    ];
    assert!(same_as(&ls, "你好", None, NOW).is_none());
}

#[test]
fn same_as_edit_needs_the_same_rewind() {
    let ls = [edit("e", "u1"), line("p")];
    assert_eq!(
        same_as(&ls, "你好", Some(&rw("u1")), NOW).map(|l| l.id.as_str()),
        Some("e")
    );
    assert!(same_as(&ls, "你好", Some(&rw("u2")), NOW).is_none());
    let other_how = Rewind {
        how: RewindHow::CodeAndConversation,
        ..rw("u1")
    };
    assert!(same_as(&ls, "你好", Some(&other_how), NOW).is_none());
    assert_eq!(
        same_as(&ls, "你好", None, NOW).map(|l| l.id.as_str()),
        Some("p"),
        "普通那一句不认编辑那一句"
    );
}

// ── 那一行怎么画 ──

#[test]
fn row_flying_is_confirming() {
    let r = row(&line("a"), FLYING, Some(DOWN), NOW);
    assert_eq!(
        (r.said.as_str(), r.tone),
        (
            copy_text("beQueue.said.confirming", &[]).as_str(),
            Tone::Plain
        )
    );
    assert_eq!(
        (r.id.as_str(), r.text.as_str(), r.withdrawable),
        ("a", "你好", true)
    );
}

#[test]
fn row_refused_is_the_machines_said_in_error() {
    let l = Line {
        refused: Some("队满了".into()),
        ..line("a")
    };
    let r = row(&l, IDLE, Some(DOWN), NOW);
    assert_eq!((r.said.as_str(), r.tone), ("队满了", Tone::Refused));
}

#[test]
fn row_refused_without_said_says_no_why() {
    let l = Line {
        refused: Some(String::new()),
        ..line("a")
    };
    let r = row(&l, IDLE, None, NOW);
    assert_eq!(
        (r.said.as_str(), r.tone),
        (copy_text("beQueue.said.noWhy", &[]).as_str(), Tone::Refused)
    );
}

#[test]
fn row_parked_while_down_is_withdraw_held() {
    let l = Line {
        withdrawing: true,
        ..line("a")
    };
    let r = row(&l, IDLE, Some(DOWN), NOW);
    assert_eq!((r.said.as_str(), r.tone), (DOWN.withdraw_held, Tone::Faint));
    let u = Line {
        withdrawing: true,
        unclear: true,
        ..line("a")
    };
    assert_eq!(row(&u, IDLE, Some(DOWN), NOW).said, DOWN.withdraw_held);
    // 连着（撤那一问没答复、那台没断）⇒ 不借 withdrawHeld，照没回执那一句。
    assert_eq!(
        row(&l, IDLE, None, NOW).said,
        copy_text("beQueue.said.noAnswer", &[])
    );
    // 正在问 ⇒ 不算撤着没在问。
    assert_eq!(row(&l, ASKING, Some(DOWN), NOW).said, DOWN.held_said);
}

#[test]
fn row_unclear_and_expired_are_faint() {
    let u = Line {
        unclear: true,
        ..line("a")
    };
    for down in [None, Some(DOWN)] {
        let r = row(&u, IDLE, down, NOW);
        assert_eq!(
            (r.said.as_str(), r.tone),
            ("投送中断 · 结果未知\n不再补发", Tone::Faint)
        );
        let r = row(&line("a"), IDLE, down, NOW + SEEN_KEEP_MS);
        assert_eq!(
            (r.said.as_str(), r.tone),
            ("挂起过久 · 结果未知\n不再补发", Tone::Faint)
        );
    }
}

#[test]
fn row_ended_is_held_said_when_down_else_no_answer() {
    let r = row(&line("a"), IDLE, Some(DOWN), NOW);
    assert_eq!((r.said.as_str(), r.tone), (DOWN.held_said, Tone::Faint));
    let r = row(&line("a"), IDLE, None, NOW);
    assert_eq!(
        (r.said.as_str(), r.tone),
        (
            copy_text("beQueue.said.noAnswer", &[]).as_str(),
            Tone::Faint
        )
    );
}

#[test]
fn row_opening_is_not_withdrawable() {
    let l = Line {
        opening: true,
        ..line("a")
    };
    assert!(!row(&l, FLYING, None, NOW).withdrawable);
}

// ── 编辑框灰不灰 ──

#[test]
fn edit_held_is_withdrawing_not_refused() {
    let held = [Line {
        withdrawing: true,
        ..edit("e", "u1")
    }];
    assert!(edit_held(&held, "u1"));
    assert!(!edit_held(&held, "u2"));
    assert!(!edit_held(&[edit("e", "u1")], "u1"), "撤完不再撤着 ⇒ 不灰");
    let refused = [Line {
        withdrawing: true,
        refused: Some("x".into()),
        ..edit("e", "u1")
    }];
    assert!(!edit_held(&refused, "u1"), "拒过的没进它的队、退不了");
    assert!(
        !edit_held(
            &[Line {
                withdrawing: true,
                ..line("p")
            }],
            "u1"
        ),
        "普通那一句不算"
    );
}

#[test]
fn edit_unclear_until_dropped() {
    let ls = [Line {
        unclear: true,
        ..edit("e", "u1")
    }];
    assert!(edit_unclear(&ls, "u1"));
    assert!(!edit_unclear(&ls, "u2"));
    assert!(!edit_unclear(&[], "u1"), "撤掉（本地拿掉）⇒ 解开");
    assert!(!edit_unclear(&[edit("e", "u1")], "u1"));
}

// ── 几格同时在时谁先 ──

#[test]
fn due_order_refused_and_flying_before_withdrawing() {
    let both = Line {
        refused: Some("队满了".into()),
        withdrawing: true,
        ..line("a")
    };
    assert_eq!(due(&both, IDLE, NOW), Due::Leave, "拒过的撤着：不问那台");
    let w = Line {
        withdrawing: true,
        ..line("a")
    };
    assert_eq!(due(&w, FLYING, NOW), Due::Leave, "在飞的撤着：等那一问回来");
}

#[test]
fn after_cut_sent_wins_over_queued() {
    assert_eq!(
        after_cut(Ok(&list(vec![item("a", "排着（夹具）")], &["a"])), "a"),
        PutEnd::Sent
    );
}

#[test]
fn row_order_flying_then_refused_then_unclear_then_expired() {
    let refused = Line {
        refused: Some("队满了".into()),
        ..line("a")
    };
    assert_eq!(
        row(&refused, FLYING, None, NOW).said,
        copy_text("beQueue.said.confirming", &[])
    );
    let both = Line {
        unclear: true,
        ..line("a")
    };
    assert_eq!(
        row(&both, IDLE, None, NOW + SEEN_KEEP_MS).said,
        "投送中断 · 结果未知\n不再补发",
        "说不清在挂过寿命前"
    );
}
