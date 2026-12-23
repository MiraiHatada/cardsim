//! 見つかった手順を、値を与えず seed の乱数で指して勝つ。

mod common;

use std::collections::BTreeSet;

use cardsim_core::CardId;
use cardsim_solve::{Answer, solve};

use common::*;

#[test]
fn a_found_plan_wins_with_seeded_values() {
    let db = db();
    // 相手が山札から引いたカードを集める。手順の分岐は何を引いても適合するので、違うカードが出る seed でも通る。
    let mut drawn_kinds: BTreeSet<CardId> = BTreeSet::new();
    let mut with_enemy_draw = 0;
    for (name, game, length) in found_positions(&db) {
        let question = own(&game);
        let solution = solve(&db, &question, |_| true).expect("the position is supported");
        let Answer::Found(plan) = solution.answer else {
            panic!("{name} must be found: {:?}", solution.answer);
        };
        assert_eq!(
            plan.length(),
            length,
            "{name}: the plan is not the intended one"
        );
        let mut drawn = Vec::new();
        // 手順を多くの seed で指す。出た値で手順の分岐をたどる。
        for seed in 0..32u64 {
            drawn.extend(follow(&db, &question, &plan, seed, name));
        }
        if !drawn.is_empty() {
            with_enemy_draw += 1;
        }
        drawn_kinds.extend(drawn);
    }
    assert!(
        with_enemy_draw > 0,
        "the positions include draws for the enemy"
    );
    assert!(
        drawn_kinds.len() > 1,
        "the seeds draw different cards for the enemy: {drawn_kinds:?}"
    );
}
