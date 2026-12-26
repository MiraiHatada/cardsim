//! `keep_going` による打ち切り。`solve` と `find` に共通する。

mod common;

use cardsim_core::{CardDb, Game};
use cardsim_solve::{Answer, Question, Solution, find, solve};

use common::*;

type Search = fn(&CardDb, &Question, &mut dyn FnMut(u64) -> bool) -> Solution;

const SEARCHES: [(&str, Search); 2] = [
    ("solve", |db, question, keep_going| {
        solve(db, question, keep_going)
    }),
    ("find", |db, question, keep_going| {
        find(db, question, keep_going)
    }),
];

/// 手順が見つかる局面と、調べ切って「無い」と分かる局面。最後の値は手順が見つかるかどうか。
fn positions() -> Vec<(&'static str, CardDb, Game, bool)> {
    let cards = db();
    let (_, found, _) = found_positions(&cards)
        .into_iter()
        .find(|(name, ..)| *name == "two random arrows")
        .expect("the position is in the list");
    let (secret, no_win) = secret_choice_position();
    vec![
        ("two random arrows", cards, found, true),
        ("the opponent's secret choice", secret, no_win, false),
    ]
}

#[test]
fn a_search_stops_at_the_step_limit_without_denying_a_win() {
    for (name, db, game, wins) in positions() {
        let question = own(&game);
        for (search, run) in SEARCHES {
            let full = run(&db, &question, &mut |_| true);
            let as_expected = if wins {
                matches!(full.answer, Answer::Found(_))
            } else {
                matches!(full.answer, Answer::NoWin { .. })
            };
            assert!(as_expected, "{search}, {name}: {:?}", full.answer);
            for limit in 0..full.steps {
                let cut = run(&db, &question, &mut |steps| steps < limit);
                // `find` は何手まで調べ切ったか分からないので `tested` は0。`solve` は調べ切った手数になる。
                let unknown = match cut.answer {
                    Answer::Unknown { tested } => search == "solve" || tested == 0,
                    Answer::Found(_) | Answer::NoWin { .. } => false,
                };
                assert!(unknown, "{search}, {name}: limit {limit}: {:?}", cut.answer);
                assert_eq!(cut.steps, limit, "{search}, {name}: limit {limit}");
            }
            // 上限が探索に必要な実行回数と等しければ、上限なしで探索した結果と一致する。
            assert_eq!(
                run(&db, &question, &mut |steps| steps < full.steps),
                full,
                "{search}, {name}"
            );
        }
    }
}

#[test]
fn keep_going_is_asked_before_each_step_with_the_steps_so_far() {
    for (name, db, game, _) in positions() {
        let question = own(&game);
        for (search, run) in SEARCHES {
            let mut asked = Vec::new();
            let full = run(&db, &question, &mut |steps| {
                asked.push(steps);
                true
            });
            assert_eq!(
                asked,
                (0..full.steps).collect::<Vec<_>>(),
                "{search}, {name}"
            );
        }
    }
}

#[test]
fn a_search_never_allowed_to_step_answers_unknown() {
    for (name, db, game, _) in positions() {
        let question = own(&game);
        for (search, run) in SEARCHES {
            let cut = run(&db, &question, &mut |_| false);
            assert_eq!(
                cut.answer,
                Answer::Unknown { tested: 0 },
                "{search}, {name}"
            );
            assert_eq!(cut.steps, 0, "{search}, {name}");
        }
    }
}
