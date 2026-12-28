//! 手札に加える・引く効果。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use cardsim_core::{Action, Evolution, Pick, Seat};

// デッキに戻した枚数Xは、繰り返しの各回で数え直す [rule:hand-to-deck.count-twice]。
// 2回ともXは同じ値になるので、Xの数え直しは盤面で見分けられない。確かめるのは、繰り返しが2回あること。
#[test]
fn shakudo_returns_all_hand_to_deck_and_draws_the_same_count() {
    let db = common::card_db();

    let mut g = setup(
        &db,
        &[SHAKUDO, QUICKBLADER, QUICKBLADER, QUICKBLADER, QUICKBLADER],
        10,
    );
    // デッキに十分なカードを用意する。
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 20]);
    let deck_before = g.player(Seat::First).deck.len();

    // (card:10554120) をプレイする。手札は5枚から4枚になる。
    g.step(&db, Action::Play { hand: 0 }).unwrap();

    // 「手札すべてをデッキに戻し、戻した枚数を引く」を2回行う。
    // どちらも4枚戻して4枚引くので、手札は4枚、デッキの枚数も変わらない。
    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 4);
    assert_eq!(
        me.deck.len(),
        deck_before,
        "as many cards come back as went to the deck"
    );
    // 引いた4枚は同じコストなので、繰り返しのたびに相手のリーダーへ4ダメージ。
    assert_eq!(
        g.player(Seat::Second).life,
        12,
        "4 damage in each of the two repetitions"
    );
}

/// 《文面:10251310》
/// 3種がこの順に手札に加わる。
#[test]
fn curse_party_adds_three_tokens() {
    let db = common::card_db();
    let mut g = setup(&db, &[10251310], 2);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let hand: Vec<u32> = g
        .player(Seat::First)
        .hand
        .iter()
        .map(|h| h.card().raw())
        .collect();
    assert_eq!(hand, vec![GHOST, SKELETON, PUTRID_ZOMBIE]);
}

/// 《文面:11054110》
///
/// 【進化時】は(card:11052310) を手札に加える。
#[test]
fn detective_nocturn_adds_the_last_will_hearing_on_evolve() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![card_on_board(&db, 600, 11054110)];

    g.step(&db, Action::Evolve { unit: 0 }).unwrap();

    assert_eq!(
        hand_ids(&g, Seat::First),
        vec![11052310],
        "the spell comes to the hand"
    );
}

/// 《文面:11051310》
#[test]
fn soul_runaway_adds_a_ghost() {
    let db = common::card_db();
    let mut g = setup(&db, &[11051310], 1);

    g.step(&db, Action::Play { hand: 0 }).unwrap();

    assert_eq!(hand_ids(&g, Seat::First), vec![GHOST]);
}

/// (card:10052310) は自分の場の超進化フォロワーを選べる。
/// 選んだフォロワーは破壊されないが、カードは2枚引く [rule:evolve.super-indestructible-own] 《カードQ&A:10052310》。
#[test]
fn soul_predation_can_choose_a_super_evolved_follower_and_still_draws_two() {
    let db = common::card_db();
    let mut g = setup(&db, &[10052310], 2);
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 10]);
    let mut target = unit(600, QUICKBLADER, 1, 1);
    target.evolution = Evolution::SuperEvolved;
    common::player_mut(&mut g, Seat::First).board = vec![target];

    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();

    let me = g.player(Seat::First);
    assert_eq!(
        me.board.len(),
        1,
        "the super evolved follower is not destroyed"
    );
    assert_eq!(me.board[0].card, CardId::new(QUICKBLADER));
    assert_eq!(me.hand.len(), 2, "draw two");
    assert_eq!(me.deck.len(), 8);
}

// (card:11152120) のドローは通常1枚。そのターンに自分のリーダーへのダメージがあれば2枚。
#[test]
fn almina_draws_two_after_the_own_leader_was_damaged() {
    let db = common::card_db();
    let mut g = setup(&db, &[ALMINA], 3);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).hand.len(), 1);

    let mut g = setup(&db, &[SPIDERESS, ALMINA], 5);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).hand.len(), 2);
}

// (card:11154120) は【ファンファーレ】と【進化時】でそれぞれ自分のリーダーに1ダメージを与える。
// 手札に加えるのは順に(card:90054120) と(card:90054110)。
#[test]
fn festive_cerberus_adds_coco_then_mimi() {
    let db = common::card_db();
    let mut g = setup(&db, &[FESTIVE_CERBERUS], 2);
    let own = g.player(Seat::First).life;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(hand_ids(&g, Seat::First), vec![COCO]);
    assert_eq!(g.player(Seat::First).life, own - 1);
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(hand_ids(&g, Seat::First), vec![COCO, MIMI]);
    assert_eq!(g.player(Seat::First).life, own - 2);
}

/// (card:10651310)。
const ADVENT_OF_THE_ELD_SIGHT: u32 = 10651310;

/// 手札9枚、墓場 `cemetery` で(card:10651310) をプレイする。
fn play_advent_with_a_full_hand(cemetery: u32) -> cardsim_core::Game {
    let db = common::card_db();
    let mut hand = [QUICKBLADER; 9];
    hand[0] = ADVENT_OF_THE_ELD_SIGHT;
    let mut g = setup(&db, &hand, 3);
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 10]);
    let me = common::player_mut(&mut g, Seat::First);
    me.cemetery = cemetery;
    me.life = 18;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g
}

/// 《文面:10651310》
///
/// 【ネクロマンス】を払えるかは引く前の墓場の数で決まる。引いたときに燃えた1枚は数えない [rule:resolve.payment-at-start]。
/// 実機では手札9枚・墓場3で1枚燃えたが、墓場を消費しなかった。
/// 処理後の墓場は `3 + 1（燃えたカード）+ 1（スペル自身）= 5`。
#[test]
fn a_card_burned_by_an_earlier_step_does_not_make_necromancy_payable() {
    let g = play_advent_with_a_full_hand(3);

    let me = g.player(Seat::First);
    assert_eq!(
        me.hand.len(),
        9,
        "8 cards after the play, and one of the 2 burns"
    );
    assert_eq!(me.cemetery, 5, "nothing is paid");
    assert_eq!(me.life, 18, "no heal");
}

/// 引く前の墓場が4なら払う。処理後の墓場は `4 + 1（燃えたカード）- 4 + 1（スペル自身）= 2` [rule:resolve.payment-at-start]。
#[test]
fn necromancy_after_a_draw_pays_when_the_cemetery_was_enough_at_the_start() {
    let g = play_advent_with_a_full_hand(4);

    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 9);
    assert_eq!(me.cemetery, 2, "4 are paid");
    assert_eq!(me.life, 20, "healed by 2");
}
