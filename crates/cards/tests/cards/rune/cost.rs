//! コスト：コストの増減と、コストを条件にする効果。

use super::*;
use crate::common;
use cardsim_core::Evolution;

// 手札で働く能力 [rule:in-hand.named-enters]。
// (card:10631110) が場に出るたびに(card:10634120) のコストが-1。
#[test]
fn kargadensra_cheapens_when_a_celestial_hand_enters() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![KARGADENSRA, CELESTIAL_GIFT], 10));
    let slot = hand_index(&g, CELESTIAL_GIFT);
    step(&mut g, &db, Action::Play { hand: slot }); // (card:10631110) 2枚

    let k = hand_card(&g, KARGADENSRA);
    assert_eq!(k.cost(db.get(k.card)), 8, "10 cost -2 for two hands");
}

/// 《文面:10332210》
/// アクトでコストが変わったフォロワーを出すと引いてカウントが減る 《カードQ&A:10332210》。
#[test]
fn truth_research_lab_engage_changes_the_cost_and_the_trigger_draws() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![TRUTH_RESEARCH_LAB, QUON], 3, 10));
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(g.player(Seat::First).board[0].countdown, Some(5));
    step(&mut g, &db, Action::Engage { unit: 0 });
    step(&mut g, &db, Action::Choose(Pick::Hand(0))); // (card:10134110)
    let quon = g
        .player(Seat::First)
        .hand
        .iter()
        .find(|h| h.card == CardId::new(QUON))
        .expect("quon stays in the hand");
    assert_eq!(
        (quon.state.cost_mod, quon.state.atk_mod, quon.state.life_mod),
        (1, 1, 1),
        "cost +1 and +1/+1"
    );
    common::player_mut(&mut g, Seat::First).pp = 8;
    let slot = hand_index(&g, QUON);
    step(&mut g, &db, Action::Play { hand: slot }); // コスト8になった(card:10134110)
    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 1, "the cost changed, so draw one");
    assert_eq!(me.board[0].countdown, Some(4), "the countdown decreases");

    // 《カードQ&A:10332210》 の3つ目。コストが元と同じに戻っていれば働かない。
    let mut g = setup(
        &db,
        &Setup::evolve(vec![TRUTH_RESEARCH_LAB, FIVE_ELEMENT_ASCETIC], 3, 10),
    );
    step(&mut g, &db, Action::Play { hand: 0 });
    common::player_mut(&mut g, Seat::First).pp = 4;
    step(&mut g, &db, Action::Play { hand: 0 }); // コストの変わっていないフォロワー
    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 0, "no cost change, so no draw");
    assert_eq!(
        me.board[0].countdown,
        Some(5),
        "the countdown does not decrease"
    );
}

/// 《文面:10333110》
/// コストが3ならコピーは出ず、変わっていれば2枚出る。
/// 超進化した本体のコピーは超進化している 《FAQ:h0bp1fbaf7qv》。
#[test]
fn truth_uniter_copies_depend_on_the_cost_and_carry_super_evolution() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![TRUTH_UNITER], 3, 10));
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(g.player(Seat::First).board.len(), 1, "cost 3, so no copies");

    let mut g = setup(&db, &Setup::evolve(vec![TRUTH_UNITER], 4, 10));
    common::player_mut(&mut g, Seat::First).hand[0]
        .state
        .cost_mod = 1; // コスト4
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(g.player(Seat::First).board.len(), 3, "two copies");
    step(&mut g, &db, Action::SuperEvolve { unit: 0 });
    let board = &g.player(Seat::First).board;
    assert_eq!(board.len(), 4, "one more at super evolve");
    assert_eq!(
        board[3].evolution,
        Evolution::SuperEvolved,
        "FAQ h0bp1fbaf7qv"
    );
}

/// 《文面:10333310》
/// 手札のフォロワーのコストが上がり、相手のフォロワーが1枚壊れる。
#[test]
fn false_ritual_raises_a_hand_cost_and_destroys_a_random_enemy() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![FALSE_RITUAL, QUON], 2, 10));
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 3, 3, Keywords::NONE, 0)];
    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Hand(0)));
    assert_eq!(hand_cost(&db, &g, QUON), 8, "cost +1");
    assert!(
        g.player(Seat::Second).board.is_empty(),
        "destroy one at random"
    );
}

/// 《文面:90034310》
/// 手札のフォロワーのコストが上がり、相手のフォロワーがすべて壊れる。
#[test]
fn false_proof_raises_follower_costs_and_destroys_the_enemy_board() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![FALSE_PROOF, QUON], 4, 10));
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(700, QUICKBLADER, 3, 3, Keywords::NONE, 0),
        unit(701, QUICKBLADER, 4, 4, Keywords::NONE, 0),
    ];
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(hand_cost(&db, &g, QUON), 8, "follower costs +1");
    assert!(
        g.player(Seat::Second).board.is_empty(),
        "destroy all enemy followers"
    );
}
