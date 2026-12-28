//! 【ファンファーレ】の条件と働き。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use crate::common::card_db;
use cardsim_core::{Action, CardId, CardKind, Evolution, Keywords, Phase, Pick, Seat};

/// 《文面:10201110》
#[test]
fn dual_blade_goblin_needs_a_super_evolved_follower() {
    let db = card_db();

    // 超進化後のフォロワーがいない: 選ぶ段階は無く、ダメージも無い。
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 1;
        p1.max_pp = 1;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10201110));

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

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Main(Seat::First));
        assert_eq!(game.player(Seat::Second).board[0].life, 5);
    }

    // 超進化後のフォロワーがいる: 選ぶ段階があり、4ダメージ。
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 1;
        p1.max_pp = 1;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10201110));
        p1.board.clear();
        let mut ally = common::make_unit(1, 10021110, CardKind::Follower, 4, 4, Keywords::NONE, 1);
        ally.evolution = Evolution::SuperEvolved;
        p1.board.push(ally);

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

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
        assert_eq!(game.phase, Phase::Main(Seat::First));

        assert_eq!(game.player(Seat::Second).board[0].life, 1); // 5 - 4
    }
}

/// 《文面:10202110》
#[test]
fn ceretta_gains_life_on_the_super_evolve_turn() {
    let db = card_db();

    // turns_taken = 6: 強化なし（2/2）。
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 2;
        p1.max_pp = 2;
        p1.turns_taken = 6;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10202110));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.board[0].atk, 2);
        assert_eq!(p1.board[0].life, 2);
        assert!(p1.board[0].keywords.contains(Keywords::WARD));
    }

    // turns_taken = 7: +0/+3（2/5）。
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 2;
        p1.max_pp = 2;
        p1.turns_taken = 7;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10202110));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.board[0].atk, 2);
        assert_eq!(p1.board[0].life, 5); // 2 + 3
        assert!(p1.board[0].keywords.contains(Keywords::WARD));
    }
}

/// 《文面:10601120》
#[test]
fn crawling_one_destroys_a_follower_with_fanfare() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 5;
    p1.max_pp = 5;
    p1.hand.clear();
    p1.hand.push(common::make_hand_card(1, 10601120));

    let p2 = common::player_mut(&mut game, Seat::Second);
    p2.board.clear();
    p2.board.push(common::make_unit(
        10,
        10041110,
        CardKind::Follower,
        8,
        8,
        Keywords::NONE,
        1,
    ));

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    assert_eq!(game.player(Seat::Second).board.len(), 0);
    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 1);
    assert_eq!(p1.board[0].atk, 4);
    assert_eq!(p1.board[0].life, 4);
    assert!(p1.board[0].keywords.contains(Keywords::BANE));
}

/// 《文面:10204110》
/// アミュレットも選べ、消滅する（フォロワーは残る）。
#[test]
fn twilight_of_fate_odin_banishes_an_enemy_card() {
    let db = common::card_db();
    let mut g = setup(&db, &[ODIN], 7);
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(700, QUICKBLADER, 1, 9, Keywords::NONE),
        board_card(&db, 701, GUILD),
    ];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(1))).unwrap();
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 1, "only the amulet is banished");
    assert_eq!(opp.board[0].card, CardId::new(QUICKBLADER));
    let me = g.player(Seat::First);
    assert!(me.board[0].keywords.contains(Keywords::STORM), "storm");
}

/// 《文面:10304120》
/// PP最大値が両方10のときだけ加える 《FAQ:4cgp1-25-7》。
#[test]
fn gilnelise_adds_ambrosia_only_when_both_max_pp_are_ten() {
    let db = common::card_db();

    let mut g = setup(&db, &[10304120], 10);
    common::player_mut(&mut g, Seat::Second).max_pp = 10;
    common::player_mut(&mut g, Seat::First).board = vec![board_card(&db, 600, 10124120)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    let me = g.player(Seat::First);
    assert_eq!((me.board[0].atk, me.board[0].life), (6, 2), "+2/-2");
    assert!(
        hand_ids(&g, Seat::First).contains(&AMBROSIA),
        "max PP is 10"
    );
    assert!(me.board[1].keywords.contains(Keywords::DRAIN), "drain");

    // 相手のPP最大値が10でない: 加えない。
    let mut g = setup(&db, &[10304120], 10);
    common::player_mut(&mut g, Seat::Second).max_pp = 9;
    common::player_mut(&mut g, Seat::First).board = vec![board_card(&db, 600, 10124120)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    assert!(!hand_ids(&g, Seat::First).contains(&AMBROSIA));

    // 【進化時】: 場のフォロワー（自分・相手どちらでも）1枚に+2/-2。
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![board_card(&db, 600, 10304120)];
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 2, 6, Keywords::NONE)];
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    let opp = g.player(Seat::Second);
    assert_eq!((opp.board[0].atk, opp.board[0].life), (4, 4), "+2/-2");
}

/// エクストラPPで10PP使えるようになっても自分のPP最大値は9なので、(card:90004330) は加わらない 《FAQ:iuagbeiqod7p》 [rule:extra-pp.not-max-pp]。
#[test]
fn gilnelise_does_not_count_the_extra_pp_as_max_pp() {
    let db = common::card_db();
    let mut g = setup(&db, &[10304120], 9);
    common::player_mut(&mut g, Seat::First).extra_pp = true;
    common::player_mut(&mut g, Seat::Second).max_pp = 10;
    common::player_mut(&mut g, Seat::First).board = vec![board_card(&db, 600, 10124120)];
    g.step(&db, Action::ArmExtraPp).unwrap();
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    assert!(!hand_ids(&g, Seat::First).contains(&AMBROSIA));
}
