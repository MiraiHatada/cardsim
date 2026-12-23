//! 【ファンファーレ】で手札に加える効果。

use super::*;
use crate::common;
use crate::common::card_db;

// (card:10071120)。
#[test]
fn marionette_lancer_fanfare() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    give_hand(&mut game, MARIONETTE_LANCER);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.hand.len(), 1);
    assert_eq!(p1.hand[0].card(), CardId::new(IMPROVED_PUPPET));
}

// (card:10571120)。
#[test]
fn blooming_technician_fanfare_and_spell_trigger() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    common::set_deck(
        &mut game,
        Seat::First,
        &[FLORAL_BLESSING, MARIONETTE_LANCER],
    );
    give_hand(&mut game, BLOOMING_TECHNICIAN);
    add_follower(&mut game, Seat::Second, 2, 10041110, 1, 5);

    // プレイしてスペルを引く
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let p1 = game.player(Seat::First);
    assert_eq!(p1.hand.len(), 1);
    assert_eq!(p1.hand[0].card(), CardId::new(FLORAL_BLESSING));

    // 引いたスペルをプレイすると、このカードのスペルをプレイしたときの能力が働き、相手のフォロワー全体に3ダメージを与える。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let p2 = game.player(Seat::Second);
    assert_eq!(p2.board[0].life, 2); // 5 - 3
}

// (card:10872120)。
#[test]
fn lazuli_adds_a_radiant_artifact() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    give_hand(&mut game, LAZULI);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.hand.len(), 1);
    assert_eq!(p1.hand[0].card(), CardId::new(RADIANT_ARTIFACT));
}

/// 《文面:10171320》
///
/// 2枚のコアが手札に加わる。
#[test]
fn artifact_charge_adds_both_cores() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[CHARGE], 1));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(hand_ids(&g, Seat::First), vec![FUTURE_CORE, PAST_CORE]);
}

/// 《文面:10172120》
///
/// ファンファーレと進化で1枚ずつ加わる。
#[test]
fn doll_user_adds_puppet_twice() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[DOLL_USER], 2));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(hand_ids(&g, Seat::First), vec![PUPPET]);
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(hand_ids(&g, Seat::First), vec![PUPPET, PUPPET]);
}

/// 《文面:10173110》
///
/// 2種類のコアがそれぞれ2回ずつ手札に加わる。
#[test]
fn miriam_adds_cores_on_fanfare_and_evolve() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[RESOLUTION_MIRIAM], 3));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(
        hand_ids(&g, Seat::First),
        vec![FUTURE_CORE, PAST_CORE, FUTURE_CORE, PAST_CORE]
    );
}

/// 《文面:10374120》
///
/// ファンファーレで(card:90074310) が手札に来る。
#[test]
fn lishena_adds_soul_solo() {
    let db = common::card_db();
    let def = db.get(CardId::new(LISHENA));
    assert!(def.rewrites.contains(&Rewrite::IndestructibleByAbilities));
    let mut g = setup(&db, &Setup::evolvable(&[LISHENA], 4));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(hand_ids(&g, Seat::First), vec![SOUL_SOLO]);
    assert_eq!(board_ids(&g, Seat::First), vec![LISHENA]);
}
