//! 破壊されたカードの再利用。

use super::*;
use crate::common;
use crate::common::card_db;

// (card:10572310)。
#[test]
fn revive_tuning_discard_and_add_destroyed() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    common::player_mut(&mut game, Seat::First)
        .tally
        .destroyed_followers = vec![CardId::new(CLUMSY_PUPPET), CardId::new(INFERIOR_TOY)];
    give_hand(&mut game, REVIVE_TUNING);
    give_hand(&mut game, SHO); // 捨てるカード

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Hand(0))).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.hand.len(), 2);
}

// (card:10871130)。
#[test]
fn zirk_adds_a_destroyed_artifact() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    common::player_mut(&mut game, Seat::First)
        .tally
        .destroyed_followers = vec![CardId::new(ANALYZE_ARTIFACT)];
    give_hand(&mut game, ZIRK);

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.hand.len(), 1);
    assert_eq!(p1.hand[0].card(), CardId::new(ANALYZE_ARTIFACT));
}
