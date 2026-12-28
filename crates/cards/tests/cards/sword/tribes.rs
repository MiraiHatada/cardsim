//! 兵士フォロワーの登場で働く能力。

use super::*;
use crate::common;
use crate::common::card_db;

// 《文面:10122120》
//
// (card:10122120)：自身の【ファンファーレ】で出た兵士フォロワーは【守護】を持ち、兵士でないフォロワーは【守護】を持たない [rule:play.tribe-enters]。
#[test]
fn luminous_mage_wards_soldiers_from_its_own_fanfare() {
    let db = card_db();
    let mut game = common::init_game(&db);
    put_in_hand(&mut game, Seat::First, &[LUMINOUS_MAGE], 5);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let board = &game.player(Seat::First).board;
    assert_eq!(board.len(), 4);
    assert!(
        !board[0].keywords.contains(Keywords::WARD),
        "the mage itself"
    );
    for u in &board[1..] {
        assert_eq!(u.card, CardId::new(STEEL_KNIGHT));
        assert!(u.keywords.contains(Keywords::WARD));
    }

    // 後からプレイした兵士でないフォロワーは【守護】を持たない。
    put_in_hand(&mut game, Seat::First, &[QUICKBLADER], 1);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let quick = game.player(Seat::First).board.last().unwrap();
    assert_eq!(quick.card, CardId::new(QUICKBLADER));
    assert!(!quick.keywords.contains(Keywords::WARD));
}

// (card:10122130)：後から出た兵士フォロワーが【突進】を持つ [rule:play.tribe-enters]。
#[test]
fn luminous_lancer_gives_rush_to_soldiers() {
    let db = card_db();
    let mut game = common::init_game(&db);
    put_in_hand(&mut game, Seat::First, &[LUMINOUS_LANCER], 2);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let board = &game.player(Seat::First).board;
    assert_eq!(board[1].card, CardId::new(KNIGHT));
    assert!(board[1].keywords.contains(Keywords::RUSH));
    // (card:10621110) は名前と違い兵士タイプを持たない。
    put_in_hand(&mut game, Seat::First, &[VALIANT_SOLDIER], 2);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let soldier = game.player(Seat::First).board.last().unwrap();
    assert_eq!(soldier.card, CardId::new(VALIANT_SOLDIER));
    assert!(
        soldier.keywords.contains(Keywords::RUSH),
        "has static Rush anyway"
    );
    assert_eq!(soldier.atk, 2, "no buff from the lancer");
}

// (card:10123140)：他のフォロワーが場に出るたびに、出たフォロワーに+1/+0と【突進】【守護】を与える [rule:play.tribe-enters]。
#[test]
fn amelia_buffs_every_other_follower() {
    let db = card_db();
    let mut game = common::init_game(&db);
    put_in_hand(&mut game, Seat::First, &[AMELIA], 8);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let board = &game.player(Seat::First).board;
    assert_eq!(board.len(), 5);
    assert_eq!(
        (board[0].atk, board[0].keywords.contains(Keywords::WARD)),
        (6, false)
    );
    for u in &board[1..] {
        assert_eq!(u.atk, 3);
        assert!(u.keywords.contains(Keywords::RUSH));
        assert!(u.keywords.contains(Keywords::WARD));
    }
}

// (card:10824120)：自分の兵士フォロワーが場に出るたびに、出た兵士に+2/+0と【突進】を与え、自身は+1/+0する [rule:play.tribe-enters]。
#[test]
fn mars_grows_with_each_soldier() {
    let db = card_db();
    let mut game = common::init_game(&db);
    put_in_hand(&mut game, Seat::First, &[MARS], 8);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let board = &game.player(Seat::First).board;
    assert_eq!(board[0].atk, 1 + 3);
    for u in &board[1..] {
        assert_eq!((u.card, u.atk), (CardId::new(KNIGHT), 3));
        assert!(u.keywords.contains(Keywords::RUSH));
    }
}

#[test]
fn luminous_knight_grows_when_soldiers_enter_and_evolve_summons_a_knight() {
    let db = card_db();
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.board = vec![card_unit(&db, 1, LUMINOUS_KNIGHT)];
    p1.turns_taken = 5;
    p1.ep = 2;
    // (card:90021120) は兵士フォロワー。(card:10621110) は名前と違い兵士フォロワーではない。
    put_in_hand(&mut game, Seat::First, &[STEEL_KNIGHT, VALIANT_SOLDIER], 3);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).board[0].atk, 2, "soldier entered");
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        game.player(Seat::First).board[0].atk,
        2,
        "the valiant soldier has no tribe"
    );
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).board.len(), 4, "knight");
    // 1 + (card:90021120) 1 + 進化2 + 進化で出た(card:90021110)（兵士）1 = 5。
    assert_eq!(game.player(Seat::First).board[0].atk, 5);
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(game.player(Seat::First).board[0].atk, 3, "1 + evolve 2");
}

// 《文面:11123310》
// すでに場にいたスノーマンフォロワーも強化されるが、他のタイプのフォロワーは強化されない。
#[test]
fn monica_tasting_grows_with_each_enhance_step() {
    let db = card_db();
    for (pp, expected) in [
        (1, vec![(1, 1), (1, 1), (1, 1)]),
        (3, vec![(1, 1), (1, 1), (3, 3)]),
        (5, vec![(1, 1), (2, 2), (4, 4), (4, 4)]),
    ] {
        let mut game = evolvable_game(&db, &[], pp);
        common::player_mut(&mut game, Seat::First).board =
            vec![follower(1, QUICKBLADER, 1, 1), card_unit(&db, 2, 90001120)];
        put_in_hand(&mut game, Seat::First, &[11123310], pp);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let board = &game.player(Seat::First).board;
        let stats: Vec<_> = board.iter().map(|u| (u.atk, u.life)).collect();
        assert_eq!(stats, expected, "pp {pp}");
    }
}

/// 相手のターン中に(card:10022110) の【ラストワード】で(card:90021110) が出る。
/// この場合も(card:10122110) は相手のターン終了まで+1/+0される 《カードQ&A:10122110》。
#[test]
fn luminous_commander_grows_from_a_knight_summoned_in_the_opponents_turn() {
    let db = card_db();
    let mut game = common::init_game(&db);
    common::player_mut(&mut game, Seat::First).board = vec![
        card_unit(&db, 1, LUMINOUS_KNIGHT),
        card_unit(&db, 2, 10022110),
    ];
    common::player_mut(&mut game, Seat::Second).board = vec![follower(3, QUICKBLADER, 3, 3)];
    game.step(&db, Action::EndTurn).unwrap();
    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: AttackTarget::Follower(1),
        },
    )
    .unwrap();
    let board = &game.player(Seat::First).board;
    assert_eq!(board.len(), 2);
    assert_eq!(board[1].card, CardId::new(KNIGHT));
    assert_eq!((board[0].atk, board[0].life), (2, 1));
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(game.player(Seat::First).board[0].atk, 1);
}
