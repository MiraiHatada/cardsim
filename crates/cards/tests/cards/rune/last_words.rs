//! 破壊に関わるトリガー。【ラストワード】と、相手のターン終了時の自壊。

use super::*;
use crate::common;
use cardsim_core::Target;

/// 《文面:90031130》
/// 交戦で破壊されると手札が1回ブーストされる。
#[test]
fn katashiro_last_words_boosts_the_hand() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![STORM_BLAST], 0, 10));
    common::player_mut(&mut g, Seat::First).board = vec![unit_from_db(&db, 600, KATASHIRO)];
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 5, 5, Keywords::NONE, 0)];
    step(
        &mut g,
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Follower(0),
        },
    );
    assert!(
        g.player(Seat::First).board.is_empty(),
        "the 2/1 is destroyed by the 5/5"
    );
    assert_eq!(spellboosts(&g, STORM_BLAST), 1, "last words boost once");
}

/// 《文面:90034110》
/// 破壊されると3回。
#[test]
fn tenkou_last_words_boosts_the_hand_three_times() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![STORM_BLAST], 0, 10));
    common::player_mut(&mut g, Seat::First).board = vec![unit_from_db(&db, 600, TENKOU)];
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 10, 10, Keywords::NONE, 0)];
    step(
        &mut g,
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Follower(0),
        },
    );
    assert!(
        g.player(Seat::First).board.is_empty(),
        "the 4/5 is destroyed by the 10/10"
    );
    assert_eq!(
        spellboosts(&g, STORM_BLAST),
        3,
        "last words boost three times"
    );
}

// 《文面:90031140》
// (card:10133320) が場に出すトークン。
#[test]
fn ravage_oni_boosts_the_hand_when_it_dies() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![BLAZE, FEELING], 10));
    let keywords = db.get(CardId::new(RAVAGE_ONI)).marks();
    common::player_mut(&mut g, Seat::First).board = vec![unit_with_tribes(
        9001,
        RAVAGE_ONI,
        3,
        3,
        keywords,
        0,
        cardsim_core::Tribes::from_id(13),
    )];
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(9002, QUICKBLADER, 5, 12, Keywords::NONE, 0)];

    // (card:90031140)（3/3）が5/12と交戦して死ぬ。
    step(
        &mut g,
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Follower(0),
        },
    );

    assert!(
        g.player(Seat::First).board.is_empty(),
        "ravage oni is destroyed"
    );
    assert_eq!(hand_card(&g, BLAZE).state().spellboosts, 1);
    assert_eq!(hand_card(&g, FEELING).state().spellboosts, 1);
}

/// 《文面:90034130》
/// 相手のターンが終わると破壊される [rule:turn-end.self-destroy]。
#[test]
fn anns_great_spirit_is_destroyed_at_the_opponent_turn_end() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![ANN_GREAT_SPIRIT], 3, 10));
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(g.player(Seat::First).board.len(), 1);
    step(&mut g, &db, Action::EndTurn);
    step(&mut g, &db, Action::EndTurn);
    assert!(
        g.player(Seat::First).board.is_empty(),
        "it is destroyed at the opponent turn end"
    );
    assert_eq!(
        g.player(Seat::First).tally.destroyed_followers,
        vec![CardId::new(ANN_GREAT_SPIRIT)],
        "the destroyed follower"
    );
    assert_eq!(
        g.player(Seat::First).cemetery,
        1,
        "destroyed, so it is in the cemetery"
    );
}
