//! 【モード】の選択。

use super::*;
use crate::common;
use crate::common::test_id;
use cardsim_core::ViewEvent;

// (card:90044310) は2つの【モード】。
#[test]
fn silver_frost_breath_both_modes() {
    let db = common::card_db();

    // 《文面:90044310》
    // 体力の減っているフォロワーだけを破壊する。
    let mut g = setup(&db, &[FROST_BREATH], 3);
    let mut damaged = follower(700, QUICKBLADER, 1, 1);
    damaged.max_life = 5;
    common::player_mut(&mut g, Seat::Second).board =
        vec![damaged, follower(701, QUICKBLADER, 1, 5)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 1, "destroy only the damaged follower");
    assert_eq!(opp.board[0].id, test_id(701));

    // 《文面:90044310》
    // 相手の手札のコストが+1になり、相手のターンが終わるまで続く。
    let mut g = setup(&db, &[FROST_BREATH], 3);
    common::player_mut(&mut g, Seat::Second).hand = vec![common::make_hand_card(1200, QUICKBLADER)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Mode(1))).unwrap();
    assert_eq!(
        g.player(Seat::Second).hand[0]
            .state()
            .cost
            .until(Seat::Second),
        1,
        "opponent hand costs +1"
    );
    g.step(&db, Action::EndTurn).unwrap();
    g.step(&db, Action::EndTurn).unwrap();
    assert_eq!(
        g.player(Seat::Second).hand[0]
            .state()
            .cost
            .until(Seat::Second),
        0,
        "until the opponent turn ends"
    );
}

// (card:10944120) の【進化時】は【モード】をもう一度選ぶ。
#[test]
fn nomagdara_evolve_repeats_the_mode_choice() {
    let db = card_db();
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.turns_taken = 5;
    p1.board = vec![common::make_unit(
        1,
        NOMAGDARA,
        CardKind::Follower,
        5,
        6,
        Keywords::WARD,
        0,
    )];
    common::player_mut(&mut game, Seat::Second).board = vec![common::make_unit(
        2,
        FIRE_LIZARD,
        CardKind::Follower,
        2,
        5,
        Keywords::NONE,
        0,
    )];
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(modes(&game, &db), vec![0, 1]);
    game.step(&db, Action::Choose(Pick::Mode(1))).unwrap();
    let enemy = &game.player(Seat::Second).board[0];
    assert_eq!((enemy.life, enemy.max_life), (1, 1));
}

#[test]
fn dragonewt_pathfinder_destroys_max_atk_enemy_for_both_modes() {
    let db = card_db();

    for (mode, expect_evolved, expect_stealth) in [(0, true, false), (1, false, true)] {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 5;
        p1.max_pp = 5;
        p1.hand = vec![common::make_hand_card(100, DRAGONEWT_PATHFINDER)];

        // 攻撃力が最大のフォロワーが1枚だけ（6。オーラと潜伏つき）なら、必ずその1枚を破壊する。
        common::player_mut(&mut game, Seat::Second).board = vec![
            common::make_unit_with_tribes(
                20,
                KNIGHT,
                CardKind::Follower,
                2,
                4,
                Keywords::NONE,
                0,
                cardsim_core::Tribes::OFFICER,
            ),
            common::make_unit_with_tribes(
                21,
                KNIGHT,
                CardKind::Follower,
                6,
                5,
                Keywords::AURA | Keywords::AMBUSH,
                0,
                cardsim_core::Tribes::OFFICER,
            ),
            common::make_unit_with_tribes(
                22,
                KNIGHT,
                CardKind::Follower,
                4,
                4,
                Keywords::NONE,
                0,
                cardsim_core::Tribes::OFFICER,
            ),
        ];

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        game.step(&db, Action::Choose(Pick::Mode(mode))).unwrap();

        let opp_ids: Vec<u32> = game
            .player(Seat::Second)
            .board
            .iter()
            .map(|u| u.id.0)
            .collect();
        assert_eq!(opp_ids, vec![test_id(20).0, test_id(22).0], "mode {mode}");

        let pathfinder = &game.player(Seat::First).board[0];
        assert_eq!(pathfinder.card, CardId::new(DRAGONEWT_PATHFINDER));
        if expect_evolved {
            assert_eq!(pathfinder.evolution, Evolution::Evolved);
            assert_eq!((pathfinder.atk, pathfinder.life), (4, 5));
            assert!(!pathfinder.keywords.contains(Keywords::RUSH));
            assert_eq!(game.player(Seat::First).ep, 2);
        } else {
            assert_eq!(pathfinder.evolution, Evolution::None);
            assert_eq!((pathfinder.atk, pathfinder.life), (2, 3));
        }
        assert_eq!(
            pathfinder.keywords.contains(Keywords::AMBUSH),
            expect_stealth,
            "mode {mode}"
        );
    }
}

/// 《文面:10743110》
///
/// 「その能力が働く。」の文が破壊より前なので、（1）の進化が破壊より先に起きる [rule:mode.at-trigger-sentence]。
#[test]
fn dragonewt_pathfinder_evolves_before_it_destroys() {
    let db = card_db();
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 5;
    p1.max_pp = 5;
    p1.hand = vec![common::make_hand_card(100, DRAGONEWT_PATHFINDER)];
    common::player_mut(&mut game, Seat::Second).board = vec![common::make_unit_with_tribes(
        21,
        KNIGHT,
        CardKind::Follower,
        6,
        5,
        Keywords::NONE,
        0,
        cardsim_core::Tribes::OFFICER,
    )];

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let moments = game
        .step_recording(&db, Action::Choose(Pick::Mode(0)))
        .unwrap();
    let steps: Vec<ViewEvent> = moments
        .iter()
        .map(|m| m.event)
        .filter(|event| {
            matches!(
                event,
                ViewEvent::Evolved { .. } | ViewEvent::Destroyed { .. }
            )
        })
        .collect();
    assert!(
        matches!(steps.first(), Some(ViewEvent::Evolved { .. })),
        "the chosen mode evolves before the text destroys: {steps:?}"
    );
    assert!(
        matches!(steps.get(1), Some(ViewEvent::Destroyed { .. })),
        "the destruction follows the evolution: {steps:?}"
    );
}

/// 《文面:11043310》
///
/// （2）は場の古い順の2枚だけを+1/+0し、（3）は(card:90001210) を3枚加える。
#[test]
fn bird_eye_view_buffs_the_two_oldest_followers() {
    let db = card_db();
    let mut game = setup(&db, &[BIRD_EYE_VIEW], 3);
    common::player_mut(&mut game, Seat::First).board = vec![
        follower(10, common::QUICKBLADER, 1, 1),
        follower(11, common::QUICKBLADER, 1, 1),
        follower(12, common::QUICKBLADER, 1, 1),
    ];

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Mode(1))).unwrap();
    game.step(&db, Action::Choose(Pick::Mode(2))).unwrap();

    let board = &game.player(Seat::First).board;
    assert_eq!(
        board.iter().map(|u| u.atk).collect::<Vec<_>>(),
        vec![2, 2, 1],
        "only the leftmost two"
    );
    assert_eq!(hand_ids(&game, Seat::First), vec![CLUE, CLUE, CLUE]);
}

/// (card:11043310) の（1）は(card:11012110) を場に出し、（4）は相手のフォロワー1枚に4ダメージ。
#[test]
fn bird_eye_view_summons_the_mouse_and_damages_a_random_enemy() {
    let db = card_db();
    let mut game = setup(&db, &[BIRD_EYE_VIEW], 3);
    common::player_mut(&mut game, Seat::Second).board =
        vec![follower(900, common::QUICKBLADER, 1, 10)];

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
    game.step(&db, Action::Choose(Pick::Mode(3))).unwrap();

    assert_eq!(board_ids(&game, Seat::First), vec![CURIOUS_MOUSE]);
    assert_eq!(game.player(Seat::Second).board[0].life, 6);
}

/// (card:10941110)。
const RIPPER_CLAWED_THIEF: u32 = 10941110;
/// (card:10703210)。元のコスト1のアミュレット。
const CITY_OF_BABELON: u32 = 10703210;

/// 《文面:11043310》
/// 《文面:11012110》
///
/// （1）の途中で誘発した能力は（2）の後ろに並ぶ [rule:mode.options-separate]。
/// 実機でも、（2）の+1/+0の後に(card:11012110) が+2/+1した。
#[test]
fn the_mouse_summoned_by_a_mode_reacts_after_the_remaining_mode() {
    let db = card_db();
    let mut game = setup(&db, &[BIRD_EYE_VIEW], 3);
    common::player_mut(&mut game, Seat::First).board = vec![
        unit(&db, 10, RIPPER_CLAWED_THIEF),
        unit(&db, 11, CITY_OF_BABELON),
    ];

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
    let moments = game
        .step_recording(&db, Action::Choose(Pick::Mode(1)))
        .unwrap();

    let order: Vec<String> = common::event_trace(&moments)
        .into_iter()
        .filter(|line| line.starts_with("stats changed") || line.starts_with("fired"))
        .collect();
    assert_eq!(
        order,
        vec![
            format!("stats changed {RIPPER_CLAWED_THIEF}"),
            format!("stats changed {CURIOUS_MOUSE}"),
            format!("fired First {CURIOUS_MOUSE}"),
            format!("stats changed {CURIOUS_MOUSE}"),
        ]
    );
    let stats: Vec<(i32, i32)> = game
        .player(Seat::First)
        .board
        .iter()
        .filter(|u| u.card != CardId::new(CITY_OF_BABELON))
        .map(|u| (u.atk, u.life))
        .collect();
    assert_eq!(stats, vec![(2, 1), (4, 2)]);
}
