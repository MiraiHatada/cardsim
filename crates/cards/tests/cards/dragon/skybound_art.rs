//! 【奥義】・【解放奥義】のゲージとカード。

use super::*;
use crate::common;

#[test]
fn counter_increments_for_ep_sep_and_effect_only_on_own_hand() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.turns_taken = 7;
    p1.pp = 10;
    p1.max_pp = 10;
    p1.ep = 2;
    p1.sep = 2;
    p1.board = vec![
        common::make_unit(1, QUICKBLADER, CardKind::Follower, 1, 1, Keywords::NONE, 1),
        common::make_unit(2, QUICKBLADER, CardKind::Follower, 1, 1, Keywords::NONE, 1),
    ];
    p1.hand = vec![
        common::make_hand_card(100, MEG),
        common::make_hand_card(101, VYR),
    ];
    common::player_mut(&mut game, Seat::Second).hand = vec![common::make_hand_card(200, MEG)];

    // 1. EPの進化で増えるのは自分の手札のカードの evolutions_seen だけ。
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).hand[0].state().evolutions_seen, 1);
    assert_eq!(game.player(Seat::First).hand[1].state().evolutions_seen, 1);
    assert_eq!(game.player(Seat::Second).hand[0].state().evolutions_seen, 0);

    // 2. 効果の進化（7ターン目に(card:10401120) をプレイ）でも残りの手札の evolutions_seen が増える。
    game.step(&db, Action::Play { hand: 1 }).unwrap();
    assert_eq!(
        game.player(Seat::First).board[2].evolution,
        Evolution::Evolved
    );
    assert_eq!(game.player(Seat::First).hand[0].state().evolutions_seen, 2);
    assert_eq!(game.player(Seat::Second).hand[0].state().evolutions_seen, 0);

    // 3. 超進化でも増える（evolved_this_turn を偽に戻してから）。
    common::player_mut(&mut game, Seat::First).evolved_this_turn = false;
    game.step(&db, Action::SuperEvolve { unit: 1 }).unwrap();
    assert_eq!(game.player(Seat::First).hand[0].state().evolutions_seen, 3);
    assert_eq!(game.player(Seat::Second).hand[0].state().evolutions_seen, 0);

    // 後から引いたカードの evolutions_seen は0から始まる。
    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(game.player(Seat::First).hand[0].state().evolutions_seen, 3);
    assert_eq!(
        game.player(Seat::First)
            .hand
            .last()
            .unwrap()
            .state()
            .evolutions_seen,
        0
    );
}

#[test]
fn meg_gauge_nine_vs_ten_and_ward_on_original_cost_two_follower() {
    let db = card_db();
    for (turns, seen, expected_evo, expected_atk, expected_life) in [
        (6, 3, Evolution::None, 2, 1),
        (6, 4, Evolution::SuperEvolved, 5, 4),
    ] {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.turns_taken = turns;
        p1.pp = 10;
        p1.max_pp = 10;
        let mut meg = common::make_hand_card(100, MEG);
        meg.state_mut().evolutions_seen = seen;
        p1.hand = vec![meg];

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let u = &game.player(Seat::First).board[0];
        assert_eq!(
            u.evolution,
            expected_evo,
            "gauge {}",
            turns + u32::from(seen)
        );
        assert_eq!(u.atk, expected_atk);
        assert_eq!(u.life, expected_life);
    }

    // 【守護】は場に出るフォロワーの元のコストが2のときだけ付く。
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.turns_taken = 5;
    p1.pp = 10;
    p1.max_pp = 10;
    let mut discounted_fish = common::make_hand_card(102, RIPE_FISH);
    discounted_fish.state_mut().cost = cardsim_core::Timed::settled(-1); // 変更後のコスト1、元のコスト2
    p1.hand = vec![
        common::make_hand_card(100, MEG),
        common::make_hand_card(101, QUICKBLADER),
        discounted_fish,
    ];

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(
        !game.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::WARD)
    );

    // コスト1のフォロワーでは【守護】が付かない。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(
        !game.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::WARD)
    );

    // 元のコスト2なら、手札でのコストが変わっていても【守護】が付く。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(
        game.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::WARD)
    );
}

#[test]
fn mugen_gains_storm_at_15_and_super_evolve_destroys_two() {
    let db = card_db();
    for (seen, has_storm) in [(4, false), (5, true)] {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.turns_taken = 10;
        p1.pp = 10;
        p1.max_pp = 10;
        let mut mugen = common::make_hand_card(100, MUGEN);
        mugen.state_mut().evolutions_seen = seen;
        p1.hand = vec![mugen];

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let u = &game.player(Seat::First).board[0];
        assert_eq!(u.keywords.contains(Keywords::STORM), has_storm);
    }

    // 【超進化時】に相手のフォロワー2枚を選んで破壊。
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.turns_taken = 7;
    p1.pp = 10;
    p1.max_pp = 10;
    p1.sep = 2;
    p1.board = vec![common::make_unit(
        1,
        MUGEN,
        CardKind::Follower,
        10,
        8,
        Keywords::NONE,
        1,
    )];
    common::player_mut(&mut game, Seat::Second).board = vec![
        common::make_unit(
            201,
            QUICKBLADER,
            CardKind::Follower,
            1,
            5,
            Keywords::NONE,
            1,
        ),
        common::make_unit(
            202,
            QUICKBLADER,
            CardKind::Follower,
            1,
            5,
            Keywords::NONE,
            1,
        ),
        common::make_unit(
            203,
            QUICKBLADER,
            CardKind::Follower,
            1,
            5,
            Keywords::NONE,
            1,
        ),
    ];

    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    game.step(&db, Action::Choose(Pick::Enemy(2))).unwrap();
    let enemy = &game.player(Seat::Second).board;
    assert_eq!(enemy.len(), 1);
    assert_eq!(enemy[0].id.0, test_id(202).0);
}
