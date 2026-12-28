//! 手札を増やす：デッキから引く・手札に加える・手札を戻して引き直す。

use super::*;
use crate::common;
use cardsim_core::{Outcome, Phase};

// 《文面:10632310》
// 対象が無ければプレイできず、選ぶと破壊して2枚引く [rule:choose.not-enough]。
#[test]
fn normal_erosion_needs_a_celestial_hand() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![NORMAL_EROSION], 10));
    let playable = |g: &Game| {
        g.legal_actions(&db)
            .iter()
            .any(|a| matches!(a, Action::Play { hand: 0 }))
    };
    assert!(!playable(&g), "cannot play without a celestial hand");

    common::player_mut(&mut g, Seat::First).board = vec![unit_with_tribes(
        9001,
        CELESTIAL_HAND,
        1,
        1,
        Keywords::NONE,
        1,
        cardsim_core::Tribes::ENCROACHER,
    )];
    assert!(playable(&g));
    let deck = g.player(Seat::First).deck.len();
    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Ally(0)));

    let me = g.player(Seat::First);
    assert!(me.board.is_empty(), "the chosen hand is destroyed");
    assert_eq!(
        me.tally.destroyed_followers,
        vec![CardId::new(CELESTIAL_HAND)],
        "the destroyed follower"
    );
    assert_eq!(
        me.cards_sent_to_cemetery, 2,
        "the destroyed follower and the spell itself"
    );
    assert_eq!(me.deck.len(), deck - 2, "draw two");
}

// デッキが空の状態でドローすると敗北する [rule:zones.deck-out]。相手に引かせた場合も敗北する。
#[test]
fn happy_flower_makes_the_opponent_draw_and_lose() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![HAPPY], 10));
    common::player_mut(&mut g, Seat::Second).deck.clear();
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(g.phase, Phase::Over(Outcome::Win(Seat::First)));
}

/// 《文面:10231120》
/// 戻したカードはデッキにあり、引くのはスペル。
/// 選ぶカードが無くても働く。
/// 《カードQ&A:10101110》 も、手札が1枚だけでも【ファンファーレ】が働く。
#[test]
fn librarian_returns_a_card_and_draws_a_spell() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![MAGIC_LIBRARIAN, QUON], 2, 10));
    common::set_deck(&mut g, Seat::First, &[WISDOM; 40]);
    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Hand(0))); // (card:10134110) を戻す
    assert_eq!(
        hand_ids(&g, Seat::First),
        vec![WISDOM],
        "the drawn card is a spell"
    );
    assert!(
        common::deck_ids(g.player(Seat::First).deck.cards()).contains(&QUON),
        "the returned card is in the deck"
    );

    let mut g = setup(&db, &Setup::evolve(vec![MAGIC_LIBRARIAN], 2, 10));
    common::set_deck(&mut g, Seat::First, &[WISDOM; 40]);
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(
        hand_ids(&g, Seat::First),
        vec![WISDOM],
        "it draws even when the hand is only this card"
    );
}

// (card:10031310)：1コストのスペル。デッキから1枚引く。
#[test]
fn wisdom_draws_a_card() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![WISDOM], 1, 7));
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 5]);
    assert_eq!(g.player(Seat::First).hand.len(), 1);
    step(&mut g, &db, Action::Play { hand: 0 });
    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 1);
    assert_eq!(me.hand[0].card(), CardId::new(QUICKBLADER));
}

// (card:10431110)：ファンファーレでデッキからスペルを1枚引く。
#[test]
fn philosopher_draws_a_spell() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![PHILOSOPHER], 3, 7));
    common::set_deck(&mut g, Seat::First, &[WISDOM, QUICKBLADER]);
    step(&mut g, &db, Action::Play { hand: 0 });
    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 1);
    assert_eq!(me.hand[0].card(), CardId::new(WISDOM));
}

// (card:10531310)：手札1枚を捨ててデッキから2枚引く。
#[test]
fn flow_shift_discards_a_card_and_draws_two() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![FLOW_SHIFT, QUICKBLADER], 2, 7));
    common::set_deck(&mut g, Seat::First, &[WISDOM; 5]);

    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Hand(0)));

    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 2);
    assert_eq!(me.hand[0].card(), CardId::new(WISDOM));
    assert_eq!(me.hand[1].card(), CardId::new(WISDOM));
}

// (card:10831120)：ファンファーレで(card:90031310) を手札に加える。
#[test]
fn poppy_adds_a_manaria_missile() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![POPPY], 2, 7));
    step(&mut g, &db, Action::Play { hand: 0 });

    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 1);
    assert_eq!(me.hand[0].card(), CardId::new(MANARIA_MISSILE));
}

// (card:10931310)：(card:10031320) 3枚を手札に加える。
#[test]
fn overreaction_adds_three_summon_truths() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![OVERREACTION], 1, 7));
    step(&mut g, &db, Action::Play { hand: 0 });

    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 3);
    for h in &me.hand {
        assert_eq!(h.card(), CardId::new(SUMMON_TRUTH));
    }
}

// (card:10932120)：手札すべてをデッキに戻し、戻した枚数と同じ数だけ引き直す。
#[test]
fn noble_philosopher_returns_the_hand_and_redraws() {
    let db = common::card_db();
    let mut g = setup(
        &db,
        &Setup::evolve(vec![NOBLE_PHILOSOPHER, QUICKBLADER, QUICKBLADER], 3, 7),
    );
    common::set_deck(&mut g, Seat::First, &[WISDOM; 5]);

    step(&mut g, &db, Action::Play { hand: 0 });

    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 2);
}

/// (card:10131120) で戻した(card:10032120) は、引き直してもコストが5のまま 《カードQ&A:10131120#1》。
/// 戻したカードは続けて引くことがある 《FAQ:zovycv1914》。
#[test]
fn apprentice_astrologer_redraws_the_returned_blaze_with_its_cost() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![10131120, BLAZE], 10));
    common::player_mut(&mut g, Seat::First).deck.clear();
    let blaze = hand_card_mut(&mut g, BLAZE);
    blaze.state_mut().spellboosts = 5;
    blaze.state_mut().cost = cardsim_core::Timed::settled(-5);
    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Hand(0)));
    assert_eq!(hand_ids(&g, Seat::First), vec![BLAZE]);
    assert_eq!(hand_cost(&db, &g, BLAZE), 5);
}

/// 手札がこのカード1枚でも働き、戻さずに1枚引いて土の印を+1する 《カードQ&A:10131120#2》。
#[test]
fn apprentice_astrologer_alone_in_hand_draws_and_adds_a_sigil() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![10131120], 10));
    common::set_deck(&mut g, Seat::First, &[WISDOM; 3]);
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(hand_ids(&g, Seat::First), vec![WISDOM]);
    let shard = board_unit(&g, Seat::First, SIGIL_SHARD).expect("the sigil shard");
    assert_eq!(shard.sigils, 1);
}
