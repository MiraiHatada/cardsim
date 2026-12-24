//! ダメージを与える効果と、ダメージによる破壊。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use crate::common::card_db;
use crate::common::test_id;
use cardsim_core::{Action, CardKind, Keywords, Phase, Pick, Seat};

/// 《文面:10103310》
/// 攻撃力最大だけが破壊され、残りは1ダメージ。
#[test]
fn thunder_of_the_gods_kills_the_biggest_then_hits_all() {
    let db = common::card_db();
    let mut g = setup(&db, &[10103310], 4);
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(700, QUICKBLADER, 1, 3, Keywords::NONE),
        unit(701, QUICKBLADER, 5, 5, Keywords::NONE),
    ];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 1, "the largest 5/5 is destroyed");
    assert_eq!(opp.board[0].life, 2, "the rest take 1 damage");
}

/// 《文面:10102110》
#[test]
fn apollon_deals_one_to_all_on_fanfare_and_evolve() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 3;
    p1.max_pp = 3;
    p1.turns_taken = 5;
    p1.ep = 1;
    p1.hand.clear();
    p1.hand.push(common::make_hand_card(1, 10102110));

    let p2 = common::player_mut(&mut game, Seat::Second);
    p2.board.clear();
    p2.board.push(common::make_unit(
        10,
        10041110,
        CardKind::Follower,
        2,
        1,
        Keywords::NONE,
        1,
    ));
    p2.board.push(common::make_unit(
        20,
        10041110,
        CardKind::Follower,
        3,
        3,
        Keywords::NONE,
        1,
    ));

    // プレイ: 2/1は破壊され、3/3は3/2になる。
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let p2 = game.player(Seat::Second);
    assert_eq!(p2.board.len(), 1);
    assert_eq!(p2.board[0].life, 2);

    // 進化: 3/2は3/1、このカードは3/4になる。
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();

    let p2 = game.player(Seat::Second);
    assert_eq!(p2.board[0].life, 1);
    let p1 = game.player(Seat::First);
    assert_eq!(p1.board[0].atk, 3);
    assert_eq!(p1.board[0].life, 4);
}

/// 《文面:10802110》
#[test]
fn alphied_deals_four_and_gains_storm() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 4;
    p1.max_pp = 4;
    p1.turns_taken = 5;
    p1.ep = 1;
    p1.hand.clear();
    p1.hand.push(common::make_hand_card(1, 10802110));

    let p2 = common::player_mut(&mut game, Seat::Second);
    p2.board.clear();
    p2.board.push(common::make_unit(
        10,
        10041110,
        CardKind::Follower,
        5,
        5,
        Keywords::NONE,
        1,
    ));

    // プレイ: 相手のフォロワーに4ダメージ。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    assert_eq!(game.player(Seat::Second).board[0].life, 1); // 5 - 4

    // 進化: 【疾走】を得て3/5になる。
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board[0].atk, 3); // 1 + 2
    assert_eq!(p1.board[0].life, 5); // 3 + 2
    assert!(p1.board[0].keywords.contains(Keywords::STORM));
}

/// 《文面:90004130》
/// どのフォロワーも選べないときも、リーダーには6ダメージ 《カードQ&A:90004130》。
#[test]
fn abyssal_demon_hits_followers_and_the_leader() {
    let db = common::card_db();

    let mut g = setup(&db, &[90004130], 5);
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(700, QUICKBLADER, 1, 9, Keywords::NONE),
        unit(701, QUICKBLADER, 1, 9, Keywords::NONE),
    ];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(1))).unwrap();
    let opp = g.player(Seat::Second);
    assert!(
        opp.board.iter().all(|u| u.life == 3),
        "6 damage to two followers"
    );
    assert_eq!(opp.life, 14, "6 damage to them and the enemy leader");

    // 相手の場にフォロワーがいないとき: リーダーに6ダメージ。
    let mut g = setup(&db, &[90004130], 5);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::Second).life, 14);
}

/// 《文面:90004320》
/// 選んだ1枚だけが破壊される。
#[test]
fn magnificent_proof_destroys_one_follower() {
    let db = common::card_db();
    let mut g = setup(&db, &[90004320], 1);
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(700, QUICKBLADER, 1, 9, Keywords::NONE),
        unit(701, QUICKBLADER, 1, 9, Keywords::NONE),
    ];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(1))).unwrap();
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 1, "only the chosen follower is destroyed");
    assert_eq!(opp.board[0].id, test_id(700));
}

/// 《文面:90004330》
/// フォロワー1枚とリーダーに5ずつ。
#[test]
fn dry_ambrosia_hits_one_follower_and_the_leader() {
    let db = common::card_db();
    let mut g = setup(&db, &[AMBROSIA], 5);
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 9, Keywords::NONE)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board[0].life, 4, "5 damage to a random follower");
    assert_eq!(opp.life, 15, "5 damage to the enemy leader");
}

/// 《文面:10404110》
/// 相手の場が空なら、5回ともリーダーに当たる。ゲージが足りなければ働かない。
#[test]
fn sandalphon_hits_five_times_only_at_the_full_gauge() {
    let db = card_db();
    for (turns, hit) in [(14, 0), (15, 10)] {
        let mut game = setup(&db, &[], 10);
        common::player_mut(&mut game, Seat::First).turns_taken = turns;
        let life = game.player(Seat::Second).life;
        play(&db, &mut game, 10404110, 10);
        assert_eq!(game.player(Seat::Second).life, life - hit);
    }
}

/// 《文面:10503310》
#[test]
fn world_reveal_destroys_the_strongest_and_hits_all_when_enhanced() {
    let db = card_db();
    let enemies = || {
        vec![
            unit(900, common::QUICKBLADER, 1, 5, Keywords::NONE),
            unit(901, common::QUICKBLADER, 3, 5, Keywords::NONE),
        ]
    };
    let mut game = setup(&db, &[], 5);
    common::player_mut(&mut game, Seat::Second).board = enemies();
    let life = game.player(Seat::Second).life;
    play(&db, &mut game, 10503310, 5);
    let opp = game.player(Seat::Second);
    assert_eq!(opp.board.len(), 1);
    assert_eq!((opp.board[0].atk, opp.board[0].life), (1, 5));
    assert_eq!(opp.life, life);
    assert_eq!(game.player(Seat::First).hand.len(), 2);

    let mut game = setup(&db, &[], 10);
    common::player_mut(&mut game, Seat::Second).board = enemies();
    play(&db, &mut game, 10503310, 10);
    let opp = game.player(Seat::Second);
    assert_eq!(opp.board[0].life, 1);
    assert_eq!(opp.life, life - 4);
}

/// 《文面:10903110》
#[test]
fn warden_counts_neutral_cards_after_adding_one() {
    let db = card_db();
    let mut game = setup(&db, &[], 5);
    common::player_mut(&mut game, Seat::Second).board =
        vec![unit(900, common::QUICKBLADER, 1, 5, Keywords::NONE)];
    play(&db, &mut game, 10903110, 5);
    assert_eq!(hand_ids(&game, Seat::First), vec![10901110]);
    assert_eq!(game.player(Seat::Second).board[0].life, 4);
}

/// 《文面:10701310》
#[test]
fn decadent_tear_banishes_without_a_destruction_record() {
    let db = card_db();
    let mut game = setup(&db, &[10701310], 5);
    common::player_mut(&mut game, Seat::Second).board =
        vec![unit(950, common::QUICKBLADER, 1, 5, Keywords::NONE)];
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    let opp = game.player(Seat::Second);
    assert!(opp.board.is_empty());
    assert!(opp.tally.destroyed_followers.is_empty());
}

/// 《文面:90004310》
#[test]
fn astaroth_sets_the_enemy_max_life_to_one() {
    let db = card_db();
    let mut game = setup(&db, &[], 10);
    play(&db, &mut game, 90004310, 10);
    assert_eq!(game.player(Seat::Second).life, 1);
    assert_eq!(game.player(Seat::Second).max_life, 1);
}

/// 《文面:10503310》
/// デッキが足りずに引くと、その時点で負ける。続く破壊とダメージは働かない [rule:zones.deck-out]。
#[test]
fn world_reveal_loses_on_the_draw_before_the_later_steps() {
    let db = card_db();
    let mut game = setup(&db, &[], 10);
    common::set_deck(&mut game, Seat::First, &[common::QUICKBLADER]);
    common::player_mut(&mut game, Seat::Second).board =
        vec![unit(950, common::QUICKBLADER, 3, 5, Keywords::NONE)];
    let p = common::player_mut(&mut game, Seat::Second);
    p.life = 4;
    play(&db, &mut game, 10503310, 10);
    assert_eq!(
        game.phase,
        Phase::Over(cardsim_core::Outcome::Win(Seat::Second))
    );
    let opp = game.player(Seat::Second);
    assert_eq!(opp.life, 4, "the enhanced damage never happens");
    assert_eq!(opp.board.len(), 1, "the destroy never happens");
}

/// 《文面:11102310》
#[test]
fn cupid_strike_hits_a_follower_or_the_leader_for_one() {
    let db = card_db();
    let mut g = setup(&db, &[], 2);
    hand(&mut g, Seat::First, 600, &[11102310, 11102310]);
    enemy_followers(&db, &mut g, &[2, 2]);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(1))).unwrap();
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::EnemyLeader)).unwrap();
    let opp = g.player(Seat::Second);
    assert_eq!((opp.board[0].life, opp.board[1].life), (2, 1));
    assert_eq!(opp.life, 19);
}

/// 《文面:11103110》
/// 【エンハンス_5】でプレイした後に進化しても、追加のフォロワーは出ない 《カードQ&A:11103110》。
#[test]
fn feena_adds_the_goblin_mage_only_on_an_enhanced_fanfare() {
    let db = card_db();
    for (pp, board_size) in [(4, 1), (5, 2)] {
        let mut g = setup(&db, &[11103110], pp);
        enemy_followers(&db, &mut g, &[10]);
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
        assert_eq!(g.player(Seat::Second).board[0].life, 7);
        assert_eq!(g.player(Seat::First).board.len(), board_size, "pp {pp}");

        g.step(&db, Action::Evolve { unit: 0 }).unwrap();
        g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
        assert_eq!(g.player(Seat::Second).board[0].life, 4);
        assert_eq!(g.player(Seat::First).board.len(), board_size, "pp {pp}");
    }
}
