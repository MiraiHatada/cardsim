//! 進化と【進化時】。

use super::*;
use crate::common;
use crate::common::KNIGHT;
use crate::common::QUICKBLADER;
use crate::common::card_db;
use cardsim_core::{Action, CardKind, Evolution, Keywords, Phase, Pick, Seat};

/// 《文面:10103110》
#[test]
fn phildor_destroys_an_enemy_on_evolve() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.turns_taken = 5;
    p1.ep = 1;
    p1.board.clear();
    p1.board.push(common::make_unit(
        1,
        10103110,
        CardKind::Follower,
        2,
        2,
        Keywords::NONE,
        1,
    ));

    let p2 = common::player_mut(&mut game, Seat::Second);
    p2.board.clear();
    p2.board.push(common::make_unit(
        2,
        10041110,
        CardKind::Follower,
        5,
        5,
        Keywords::NONE,
        1,
    ));

    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(game.phase, Phase::Main(Seat::First));

    assert_eq!(game.player(Seat::Second).board.len(), 0);
    let p1 = game.player(Seat::First);
    assert_eq!(p1.board[0].atk, 4); // 2 + 2
    assert_eq!(p1.board[0].life, 4); // 2 + 2
}

/// 《文面:10401120》
#[test]
fn vyrn_evolves_on_the_super_evolve_turn() {
    let db = card_db();

    // turns_taken = 6: 進化しない（2/2）。
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 2;
        p1.max_pp = 2;
        p1.turns_taken = 6;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10401120));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.board[0].atk, 2);
        assert_eq!(p1.board[0].life, 2);
    }

    // turns_taken = 7: 4/4に進化する。
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 2;
        p1.max_pp = 2;
        p1.turns_taken = 7;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10401120));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.board[0].atk, 4); // 2 + 2
        assert_eq!(p1.board[0].life, 4); // 2 + 2
    }
}

/// 《文面:10104110》
/// 超進化させたフォロワーの【進化時】は働かない 《カードQ&A:10104110》。
#[test]
fn olivier_draws_heals_and_super_evolves_another() {
    let db = common::card_db();
    let mut g = setup(&db, &[10104110], 7);
    common::player_mut(&mut g, Seat::First).life = 10;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 2, "draw two cards");
    assert_eq!(me.life, 12, "restore 2 defense to the leader");
    assert_eq!(me.pp, 2, "recover 2 PP");

    // 能力で超進化させた(card:10103110) の【進化時】は働かない。
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![
        board_card(&db, 600, 10104110),
        board_card(&db, 601, 10103110),
    ];
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 9, Keywords::NONE)];
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(1))).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(
        me.board[1].evolution,
        Evolution::SuperEvolved,
        "it super evolves"
    );
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        9,
        "super evolved by the effect, so the evolve effect does not run"
    );
}

/// 《文面:10203110》
/// 進化前のフォロワーだけが進化する（すでに進化後のものはそのまま）。
#[test]
fn bond_angel_reina_evolves_every_unevolved_follower() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    let mut evolved = unit_with_tribes(
        602,
        KNIGHT,
        2,
        2,
        Keywords::NONE,
        cardsim_core::Tribes::OFFICER,
    );
    evolved.evolution = Evolution::Evolved;
    common::player_mut(&mut g, Seat::First).board = vec![
        board_card(&db, 600, 10203110),
        unit_with_tribes(
            601,
            KNIGHT,
            1,
            1,
            Keywords::NONE,
            cardsim_core::Tribes::OFFICER,
        ),
        evolved,
    ];
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board[0].evolution, Evolution::Evolved, "the card itself");
    assert_eq!(
        me.board[1].evolution,
        Evolution::Evolved,
        "the unevolved follower"
    );
    assert_eq!(
        me.board[2].evolution,
        Evolution::Evolved,
        "already evolved, unchanged"
    );
}

/// 《文面:10203120》
/// 【エンハンス_5】でプレイすると進化した状態で場に出る。
#[test]
fn funikal_evolves_with_enhance() {
    let db = card_db();
    let mut g = setup(&db, &[FUNIKAL], 5);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        g.player(Seat::First).board[0].evolution,
        Evolution::Evolved,
        "enhance 5 evolves it"
    );
}

/// 《文面:10801120》
#[test]
fn timeless_reina_recovers_one_ep() {
    let db = card_db();
    let mut game = setup(&db, &[], 5);
    common::player_mut(&mut game, Seat::First).ep = 0;
    play(&db, &mut game, 10801120, 5);
    assert_eq!(game.player(Seat::First).ep, 1);
}

/// 《文面:10903110》
#[test]
fn warden_recovers_one_pp_on_evolve() {
    let db = card_db();
    let mut game = setup(&db, &[], 5);
    let p = common::player_mut(&mut game, Seat::First);
    p.pp = 2;
    p.board = vec![board_card(&db, 700, 10903110)];
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).pp, 3);
}

/// 能力で超進化した(card:10001130) にも超進化のルールが適用される 《カードQ&A:10104110#1》。
/// 自分のターン中は受けるダメージが0で、能力で破壊されない。攻撃でフォロワーを破壊すると相手のリーダーに1ダメージ。
#[test]
fn a_goliath_super_evolved_by_olivier_has_the_super_evolution_rules() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![
        board_card(&db, 600, 10104110),
        board_card(&db, 601, 10001130),
    ];
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 3, 1, Keywords::NONE)];
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(1))).unwrap();
    attack_follower(&mut g, &db, 1, 0);
    let goliath = &g.player(Seat::First).board[1];
    assert_eq!(goliath.evolution, Evolution::SuperEvolved);
    assert_eq!(goliath.life, goliath.max_life);
    assert_eq!(g.player(Seat::Second).life, 19);

    // (card:10151310) で選んでも破壊されない。
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(701, QUICKBLADER, 1, 1, Keywords::NONE)];
    let me = common::player_mut(&mut g, Seat::First);
    me.pp = 1;
    me.hand = vec![common::make_hand_card(800, 10151310)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(1))).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert!(g.player(Seat::Second).board.is_empty());
    assert_eq!(g.player(Seat::First).board.len(), 2);
}

/// 能力で超進化した(card:10002110) の【進化時】【超進化時】は働かない 《カードQ&A:10104110#2》。
#[test]
fn a_henriette_super_evolved_by_olivier_does_not_heal() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![
        board_card(&db, 600, 10104110),
        board_card(&db, 601, HENRIETTE),
    ];
    common::player_mut(&mut g, Seat::First).life = 10;
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(1))).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board[1].evolution, Evolution::SuperEvolved);
    assert_eq!(me.life, 10);
}
