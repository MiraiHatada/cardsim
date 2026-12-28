//! 体力・攻撃力を条件にする対象と、ステータスの変更。

use super::*;
use crate::common;

// (card:10143140) は【ファンファーレ】で相手のフォロワーすべてを-0/-9。【超進化時】に3枚引く。
#[test]
fn nightfall_dragon_fanfare_and_super_evolve() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 9;
    p1.max_pp = 9;
    p1.turns_taken = 7;
    p1.sep = 1;
    p1.hand.clear();
    p1.hand.push(common::make_hand_card(1, NIGHTFALL));

    let p2 = common::player_mut(&mut game, Seat::Second);
    p2.board.clear();
    p2.board.push(common::make_unit(
        2,
        FIRE_LIZARD,
        CardKind::Follower,
        8,
        5,
        Keywords::NONE,
        1,
    ));
    p2.board.push(common::make_unit(
        3,
        FIRE_LIZARD,
        CardKind::Follower,
        8,
        10,
        Keywords::NONE,
        1,
    ));

    // プレイで8/5は破壊され、8/10は8/1になる。
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let p2 = game.player(Seat::Second);
    assert_eq!(p2.board.len(), 1);
    assert_eq!(p2.board[0].atk, 8);
    assert_eq!(p2.board[0].life, 1);

    // 超進化で3枚引く
    let deck_len = game.player(Seat::First).deck.len();
    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.hand.len(), 3);
    assert_eq!(p1.deck.len(), deck_len - 3);
    assert_eq!(p1.board[0].atk, 12); // 9 + 3
    assert_eq!(p1.board[0].life, 12); // 9 + 3
}

/// 両方の場の、現在の体力が最大のフォロワーすべてに5ダメージ [rule:damage.highest-life-followers]。
#[test]
fn thunder_rage_hits_all_tied_max_life_followers_across_both_boards() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 3;
    p1.max_pp = 3;
    p1.hand = vec![common::make_hand_card(100, THUNDER_RAGE)];
    p1.board = vec![
        common::make_unit_with_tribes(
            10,
            KNIGHT,
            CardKind::Follower,
            2,
            7,
            Keywords::NONE,
            0,
            cardsim_core::Tribes::OFFICER,
        ),
        common::make_unit_with_tribes(
            11,
            KNIGHT,
            CardKind::Follower,
            3,
            4,
            Keywords::NONE,
            0,
            cardsim_core::Tribes::OFFICER,
        ),
    ];

    // ユニット21は最大体力10だが現在の体力は6。場で体力が最も高いのは体力7のユニット10と20。
    common::player_mut(&mut game, Seat::Second).board = vec![
        common::make_unit_with_tribes(
            20,
            KNIGHT,
            CardKind::Follower,
            1,
            7,
            Keywords::NONE,
            0,
            cardsim_core::Tribes::OFFICER,
        ),
        damaged_unit(21, 5, 6, 10),
    ];

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let b1 = &game.player(Seat::First).board;
    assert_eq!(b1.len(), 2);
    assert_eq!(b1[0].life, 2, "tied max-life ally took 5 damage");
    assert_eq!(b1[1].life, 4, "lower-life ally untouched");

    let b2 = &game.player(Seat::Second).board;
    assert_eq!(b2.len(), 2);
    assert_eq!(b2[0].life, 2, "tied max-life enemy took 5 damage");
    assert_eq!(b2[1].life, 6, "lower current life enemy untouched");

    assert_eq!(game.player(Seat::First).life, 20);
    assert_eq!(game.player(Seat::Second).life, 20);
}

/// 体力最大のリーダーすべてに3ダメージ（同点なら両方） [rule:damage.highest-life-leaders]。
#[test]
fn thunder_rage_overflow_damages_max_life_leaders() {
    let db = card_db();

    // 両リーダーの体力が同じなら両方に3ダメージ。
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 7;
    p1.max_pp = 7;
    p1.life = 18;
    p1.hand = vec![common::make_hand_card(100, THUNDER_RAGE)];
    common::player_mut(&mut game, Seat::Second).life = 18;

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).life, 15);
    assert_eq!(game.player(Seat::Second).life, 15);

    // 体力が違うときは、大きい方のリーダーだけに3ダメージ。
    for (l1, l2, exp1, exp2) in [(19, 15, 16, 15), (12, 17, 12, 14)] {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 7;
        p1.max_pp = 7;
        p1.life = l1;
        p1.hand = vec![common::make_hand_card(100, THUNDER_RAGE)];
        common::player_mut(&mut game, Seat::Second).life = l2;

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.player(Seat::First).life, exp1, "l1={l1}, l2={l2}");
        assert_eq!(game.player(Seat::Second).life, exp2, "l1={l1}, l2={l2}");
    }
}

/// 現在の体力が現在の最大体力より低いフォロワーだけを破壊する [rule:damage.damaged-follower]。
/// 体力が最大のままのフォロワーは破壊されない。
#[test]
fn blizzard_dragonewt_destroys_only_damaged_enemies() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 6;
    p1.max_pp = 6;
    p1.hand = vec![common::make_hand_card(100, BLIZZARD_DRAGONEWT)];
    p1.board = vec![damaged_unit(10, 2, 1, 3)];

    common::player_mut(&mut game, Seat::Second).board = vec![
        common::make_unit_with_tribes(
            20,
            KNIGHT,
            CardKind::Follower,
            3,
            3,
            Keywords::NONE,
            0,
            cardsim_core::Tribes::OFFICER,
        ),
        damaged_unit(21, 4, 2, 5),
        damaged_unit(22, 2, 1, 2),
    ];

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let opp_ids: Vec<u32> = game
        .player(Seat::Second)
        .board
        .iter()
        .map(|u| u.id.0)
        .collect();
    assert_eq!(opp_ids, vec![test_id(20).0]);

    let ally_board = &game.player(Seat::First).board;
    assert_eq!(ally_board.len(), 2);
    assert_eq!(ally_board[0].id.0, test_id(10).0);
    assert_eq!(ally_board[1].card, CardId::new(BLIZZARD_DRAGONEWT));
}

/// 「体力最大」は、ダメージを受けたかどうかにかかわらず、現在の体力が最も高いフォロワーを指す。
/// 10/5の(card:10002120) と4/5の(card:10001130) に5ダメージ、2/2の(card:10001110) には与えない 《カードQ&A:10341310》。
#[test]
fn thunder_rage_counts_the_current_life_of_damaged_followers() {
    let db = card_db();
    let mut game = setup(&db, &[THUNDER_RAGE], 3);
    let mut mammoth = unit(&db, 900, 10002120);
    mammoth.life = 5;
    common::player_mut(&mut game, Seat::Second).board =
        vec![mammoth, unit(&db, 901, GOLIATH), unit(&db, 902, 10001110)];
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let board = &game.player(Seat::Second).board;
    assert_eq!(board.len(), 1);
    assert_eq!(board[0].card, CardId::new(10001110));
    assert_eq!(board[0].life, 2);
}
