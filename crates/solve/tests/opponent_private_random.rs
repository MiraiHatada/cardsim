//! 相手だけが知る乱数の結果で手を選び分ける手順は、解に含めないことを確かめる。

mod common;

use cardsim_core::{CardId, Effect, Seat};
use cardsim_solve::{Answer, solve};

use common::*;

/// 相手の手札に加わったカードに応じて進化させるフォロワーを選ばないと勝てない。
/// どちらが加わったかは相手だけが知るので、答えは「無い」。
#[test]
fn a_plan_that_needs_the_opponents_secret_choice_is_not_found() {
    let (db, game) = secret_choice_position();
    let solution = solve(&db, &own(&game), |_| true);
    assert!(
        matches!(
            solution.answer,
            Answer::NoWin {
                hidden_branches: true
            }
        ),
        "the win depends on a choice only the opponent knows: {:?}",
        solution.answer
    );
}

#[test]
fn a_line_that_needs_the_opponents_secret_choice_is_not_returned() {
    let (db, game) = secret_choice_position();
    assert_find_gives_up(&db, &own(&game), "the opponent's secret choice");
}

/// 加わるカードが決まっていれば同じ局面で勝てる。上の「無い」は、選択が秘密であることだけが理由。
#[test]
fn the_same_position_is_won_when_the_added_card_is_fixed() {
    for card in [999_202, 999_203] {
        let (db, game) =
            secret_choice_position_with(Effect::AddToHand(CardId::new(card), 1.into()));
        let question = own(&game);
        let solution = solve(&db, &question, |_| true);
        let Answer::Found(plan) = solution.answer else {
            panic!("card {card}: the evolution wins: {:?}", solution.answer);
        };
        // 【守護】を倒す攻撃と、加わるカードに合わせた進化。
        assert_eq!(plan.length(), 2, "card {card}");
        follow(&db, &question, &plan, 0, "a fixed added card");
        assert_find_follows(&db, &question, 2, "a fixed added card");
        assert_eq!(game.players[Seat::First.index()].pp, 0);
    }
}
