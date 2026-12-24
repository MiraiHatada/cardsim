//! 能力とキーワードの付与・喪失。

use super::*;
use crate::common;
use crate::common::card_db;

// (card:10321310)：味方フォロワーに【守護】を与え、ランダムな相手フォロワー1枚に4ダメージ。
#[test]
fn shield_bash_wards_an_ally_and_damages_a_follower() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 2;
    p1.max_pp = 2;
    p1.hand = vec![common::make_hand_card(1, SHIELD_BASH)];
    p1.board = vec![common::make_unit(
        10,
        QUICKBLADER,
        CardKind::Follower,
        1,
        1,
        Keywords::NONE,
        1,
    )];

    common::player_mut(&mut game, Seat::Second).board = vec![common::make_unit(
        20,
        DRAGON_FOLLOWER,
        CardKind::Follower,
        5,
        5,
        Keywords::NONE,
        1,
    )];

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    assert_eq!(game.phase, Phase::Main(Seat::First));

    let p1 = game.player(Seat::First);
    assert!(p1.board[0].keywords.contains(Keywords::WARD));

    let p2 = game.player(Seat::Second);
    assert_eq!(p2.board[0].life, 1);
}

// (card:10421110)：【エンハンス_5】で【疾走】を得る。
#[test]
fn randall_gains_storm_only_when_enhanced() {
    let db = card_db();

    // 1. 2 PPでは強化しない。
    {
        let mut game = common::init_game(&db);
        put_in_hand(&mut game, Seat::First, &[RANDALL], 2);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert!(!p1.board[0].keywords.contains(Keywords::STORM));
    }

    // 2. 5 PPでは強化する。
    {
        let mut game = common::init_game(&db);
        put_in_hand(&mut game, Seat::First, &[RANDALL], 5);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert!(p1.board[0].keywords.contains(Keywords::STORM));
    }
}

// (card:10121150)：【突進】。【ファンファーレ】で超進化可能ターンなら【必殺】を得る。
// 超進化可能ターンならSEPがなくても【必殺】を得る《カードQ&A:10121150》 [rule:evolve.super-turn]。
#[test]
fn heretic_samurai_gains_bane_on_super_evolve_turn() {
    let db = card_db();

    // 1. turns_taken = 6：【必殺】なし。
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 2;
        p1.max_pp = 2;
        p1.turns_taken = 6;
        p1.hand = vec![common::make_hand_card(1, HERETIC_SAMURAI)];

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert!(p1.board[0].keywords.contains(Keywords::RUSH));
        assert!(!p1.board[0].keywords.contains(Keywords::BANE));
    }

    // 2. turns_taken = 7：【必殺】を得る。
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 2;
        p1.max_pp = 2;
        p1.turns_taken = 7;
        p1.hand = vec![common::make_hand_card(1, HERETIC_SAMURAI)];

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert!(p1.board[0].keywords.contains(Keywords::RUSH));
        assert!(p1.board[0].keywords.contains(Keywords::BANE));
    }

    // 3. 先攻9ターン目でSEPが0でも、超進化可能ターンなので【必殺】を得る。
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 2;
        p1.max_pp = 2;
        p1.turns_taken = 9;
        p1.sep = 0;
        p1.hand = vec![common::make_hand_card(1, HERETIC_SAMURAI)];

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert!(p1.board[0].keywords.contains(Keywords::BANE));
    }

    // 4. 後攻は5ターン目まで【必殺】なし、6ターン目から【必殺】を得る。
    for (turns, bane) in [(5, false), (6, true)] {
        let mut game = common::init_game(&db);
        game.step(&db, Action::EndTurn).unwrap();
        let p2 = common::player_mut(&mut game, Seat::Second);
        p2.pp = 2;
        p2.max_pp = 2;
        p2.turns_taken = turns;
        p2.hand = vec![common::make_hand_card(1, HERETIC_SAMURAI)];

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p2 = game.player(Seat::Second);
        assert_eq!(
            p2.board[0].keywords.contains(Keywords::BANE),
            bane,
            "Second turn {turns}"
        );
    }
}

#[test]
fn silent_siege_gives_rushing_knights_that_keep_rush_on_the_board() {
    let db = card_db();
    for (rally, knights) in [(9u16, 1usize), (10, 2)] {
        let mut g = hand_game(&db, &[SILENT_SIEGE], 10);
        common::player_mut(&mut g, Seat::First)
            .tally
            .followers_entered = rally;
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        let hand = &g.player(Seat::First).hand;
        assert_eq!(hand.len(), knights, "rally {rally}");
        assert!(hand.iter().all(|h| h.card() == CardId::new(STEEL_KNIGHT)));
        assert!(
            hand.iter()
                .all(|h| h.state().keywords.contains(Keywords::RUSH))
        );
    }
    let mut g = hand_game(&db, &[SILENT_SIEGE], 10);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let knight = &g.player(Seat::First).board[0];
    assert!(
        knight.keywords.contains(Keywords::RUSH),
        "carried onto the board"
    );
}

// 《文面:11124110》
#[test]
fn albert_gains_the_sweeping_strike_only_when_enhanced() {
    let db = card_db();
    for (pp, board_len, lives) in [(5, 1, vec![4, 5]), (9, 3, vec![1, 2])] {
        let mut game = evolvable_game(&db, &[11124110], pp);
        set_enemy_lives(&db, &mut game, &[4, 5]);
        common::player_mut(&mut game, Seat::Second).board[0] = common::make_unit(
            900,
            QUICKBLADER,
            CardKind::Follower,
            1,
            4,
            Keywords::WARD,
            0,
        );
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.player(Seat::First).board.len(), board_len, "pp {pp}");
        game.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: AttackTarget::Leader,
            },
        )
        .unwrap();
        let opp = game.player(Seat::Second);
        assert_eq!(opp.life, 17);
        let left: Vec<_> = opp.board.iter().map(|u| u.life).collect();
        assert_eq!(left, lives, "pp {pp}");
    }
}
