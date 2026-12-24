//! 手札を捨てる効果。

use super::*;
use crate::common;
use crate::common::card_db;

/// 《文面:10972310》
///
/// 1枚捨てて【必殺】持ちを1枚引き、デッキに重複がなければさらに2枚引く。
#[test]
fn exile_discards_draws_a_bane_portal_follower_and_two_extra_on_a_highlander_deck() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::new(&[EXILE, common::QUICKBLADER], 1));
    common::set_deck(&mut g, Seat::First, &[ISAAC, BEELZEBUB, IRON_BEAST]);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let moments = g
        .step_recording(&db, Action::Choose(Pick::Hand(0)))
        .expect("choose the discarded card");
    let me = g.player(Seat::First);
    let mut hand: Vec<u32> = me.hand.iter().map(|h| h.card().raw()).collect();
    hand.sort_unstable();
    let mut want = vec![IRON_BEAST, ISAAC, BEELZEBUB];
    want.sort_unstable();
    assert_eq!(hand, want);
    assert!(
        moments.iter().any(|moment| matches!(
            moment.event,
            cardsim_core::ViewEvent::Discarded { seat: Seat::First, card }
                if card.truth == CardId::new(common::QUICKBLADER)
        )),
        "the discarded card is the Quickblader"
    );
    assert!(
        moments.iter().any(|moment| matches!(
            moment.event,
            cardsim_core::ViewEvent::PutInCemetery { seat: Seat::First, card }
                if card == CardId::new(EXILE)
        )),
        "the played spell is the Exile"
    );
    assert_eq!(
        me.cards_sent_to_cemetery, 2,
        "the discarded card and the spell itself"
    );
}

/// 《文面:10372120》
///
/// 手札を1枚捨てて3枚引く。
#[test]
fn field_engineer_discards_one_and_draws_three() {
    let db = common::card_db();
    let mut g = setup(
        &db,
        &Setup::evolvable(&[ENGINEER, common::QUICKBLADER, common::QUICKBLADER], 5),
    );
    common::set_deck(&mut g, Seat::First, &[common::QUICKBLADER; 10]);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 4, "one left plus three drawn");
    assert_eq!(me.cemetery, 1, "the discarded card goes to the cemetery");
}

/// 《文面:10574120》
///
/// 手札を1枚捨ててデッキからスペルを1枚引く。
#[test]
fn imari_discards_a_hand_card_and_draws_a_spell() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::with_deck(&[IMARI, common::FOREST_MYSTERY], common::WISDOM, 42),
    );
    play(&mut g, &db, IMARI);
    // 手札に残るのは(card:90011310) だけ。
    let moments = g
        .step_recording(&db, Action::Choose(Pick::Hand(0)))
        .expect("choose the discarded card");
    assert!(
        moments.iter().any(|moment| matches!(
            moment.event,
            cardsim_core::ViewEvent::Discarded { seat: Seat::First, card }
                if card.truth == CardId::new(common::FOREST_MYSTERY)
        )),
        "the discarded card is the Forest Mystery"
    );
    assert_eq!(g.player(Seat::First).cemetery, 1, "discard the chosen card");
    let hand = hand_ids(&g, Seat::First);
    assert_eq!(hand.len(), 1, "draw one spell from the deck");
    assert_eq!(db.get(CardId::new(hand[0])).kind, CardKind::Spell);
}

/// 《文面:11174120》
#[test]
fn still_vesha_discards_the_whole_hand() {
    let db = card_db();
    let mut g = setup(&db, &Setup::new(&[STILL_VESHA, CAT, SUBSTITUTE], 10));
    let theirs = g.player(Seat::Second).hand.len();
    play(&mut g, &db, STILL_VESHA);

    assert!(g.player(Seat::First).hand.is_empty());
    assert_eq!(g.player(Seat::Second).hand.len(), theirs);
    assert!(
        g.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::AURA)
    );
}
