//! 【ラストワード】の条件と働き。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use crate::common::card_db;
use cardsim_core::{Action, CardKind, Evolution, Keywords, Seat};

/// 《文面:10001120》
#[test]
fn bellringer_angel_evolve_and_last_words() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.turns_taken = 5;
    p1.ep = 1;
    p1.hand.clear();
    p1.board.clear();
    p1.board.push(common::make_unit(
        1,
        10001120,
        CardKind::Follower,
        0,
        2,
        Keywords::WARD,
        0,
    ));

    let p2 = common::player_mut(&mut game, Seat::Second);
    p2.board.clear();
    p2.board.push(common::make_unit(
        2,
        10041110,
        CardKind::Follower,
        4,
        4,
        Keywords::NONE,
        1,
    ));

    let deck_len = game.player(Seat::First).deck.len();

    // 進化: 1枚引き、2/4になる。
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    let p1 = game.player(Seat::First);
    assert_eq!(p1.hand.len(), 1);
    assert_eq!(p1.deck.len(), deck_len - 1);
    assert_eq!(p1.board[0].atk, 2);
    assert_eq!(p1.board[0].life, 4);

    // 4/4の相手フォロワーを攻撃: 2/4は4ダメージで破壊され、【ラストワード】で1枚引く。
    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Follower(0),
        },
    )
    .unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 0);
    assert_eq!(p1.hand.len(), 2);
    assert_eq!(p1.deck.len(), deck_len - 2);
}

/// 《文面:10601110》
#[test]
fn turbid_people_deals_one_to_the_leader() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.board.clear();
    p1.board.push(common::make_unit(
        1,
        10601110,
        CardKind::Follower,
        2,
        1,
        Keywords::NONE,
        0,
    ));

    let p2 = common::player_mut(&mut game, Seat::Second);
    p2.life = 20;
    p2.board.clear();
    p2.board.push(common::make_unit(
        2,
        10041110,
        CardKind::Follower,
        2,
        2,
        Keywords::NONE,
        1,
    ));

    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Follower(0),
        },
    )
    .unwrap();

    assert_eq!(game.player(Seat::First).board.len(), 0);
    assert_eq!(game.player(Seat::Second).life, 19);
}

/// 《文面:10101120》
/// 破壊されると手札に加わる。
#[test]
fn observation_detective_last_words_adds_the_loupe() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, 10101120, 3, 3, Keywords::NONE)];
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 10, 10, Keywords::NONE)];
    attack_follower(&mut g, &db, 0, 0);
    assert_eq!(hand_ids(&g, Seat::First), vec![LOUPE], "the loupe");
}

/// 《文面:10203120》
/// 【エンハンス_5】でプレイすると進化した状態で場に出る。
#[test]
fn funikal_last_words_need_the_evolved_form() {
    let db = card_db();

    // 進化しているとき: 破壊されると4ダメージ。
    let mut g = setup(&db, &[], 0);
    let mut funikal = unit(600, FUNIKAL, 2, 2, Keywords::NONE);
    funikal.evolution = Evolution::Evolved;
    common::player_mut(&mut g, Seat::First).board = vec![funikal];
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 3, 5, Keywords::NONE)];
    // 相手のターンにして、相手のフォロワーで攻撃してもらう。
    g.step(&db, Action::EndTurn).unwrap();
    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Follower(0),
        },
    )
    .unwrap();
    assert!(
        g.player(Seat::First).board.is_empty(),
        "destroyed in combat"
    );
    assert!(
        g.player(Seat::Second).board.is_empty(),
        "the last words deal 4, destroying the enemy follower too"
    );

    // 進化していないとき: 【ラストワード】は働かない。
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, FUNIKAL, 2, 2, Keywords::NONE)];
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 3, 5, Keywords::NONE)];
    g.step(&db, Action::EndTurn).unwrap();
    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Follower(0),
        },
    )
    .unwrap();
    assert!(g.player(Seat::First).board.is_empty());
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        3,
        "no 4 damage before evolution"
    );
}

/// 《文面:11101110》
/// コスト1と3のフォロワー、コスト2のスペルは引かない。
#[test]
fn delivery_goblin_mage_draws_only_a_two_cost_follower() {
    let db = card_db();
    let mut g = setup(&db, &[], 10);
    common::set_deck(
        &mut g,
        Seat::First,
        &[QUICKBLADER, 11101110, 11103310, 10001110],
    );
    common::player_mut(&mut g, Seat::First).board = vec![unit(700, 11101110, 2, 2, Keywords::NONE)];
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(900, QUICKBLADER, 5, 5, Keywords::NONE)];
    attack_follower(&mut g, &db, 0, 0);
    assert!(g.player(Seat::First).board.is_empty());
    assert_eq!(hand_ids(&g, Seat::First), [10001110]);
    assert_eq!(g.player(Seat::First).deck.len(), 3);
}
