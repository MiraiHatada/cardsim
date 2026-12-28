//! ダメージと破壊。

use super::*;
use crate::common;

// (card:10343310) は味方のフォロワー1枚に1ダメージを与え、相手のフォロワー1枚へ3ダメージ。覚醒していればドラゴン・フォロワーを1枚引く。
#[test]
fn blue_flame_fury_damages_and_draws_when_overflow() {
    let db = card_db();

    // 1. PP最大値6: 引かない
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 1;
        p1.max_pp = 6;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10343310));
        p1.board.clear();
        p1.board.push(common::make_unit(
            10,
            FIRE_LIZARD,
            CardKind::Follower,
            5,
            5,
            Keywords::NONE,
            1,
        ));

        let p2 = common::player_mut(&mut game, Seat::Second);
        p2.board.clear();
        p2.board.push(common::make_unit(
            20,
            FIRE_LIZARD,
            CardKind::Follower,
            5,
            5,
            Keywords::NONE,
            1,
        ));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Ally(0))).unwrap();

        assert_eq!(game.player(Seat::First).board[0].life, 4);
        assert_eq!(game.player(Seat::Second).board[0].life, 2);
        assert_eq!(game.player(Seat::First).hand.len(), 0);
    }

    // 2. PP最大値7: ドラゴン・フォロワーを引く
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 1;
        p1.max_pp = 7;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10343310));
        p1.board.clear();
        p1.board.push(common::make_unit(
            10,
            FIRE_LIZARD,
            CardKind::Follower,
            5,
            5,
            Keywords::NONE,
            1,
        ));

        // デッキはロイヤル・フォロワーとドラゴン・フォロワー。条件に合うドラゴン・フォロワーは(card:10241120) だけ。
        common::set_deck(&mut game, Seat::First, &[10021110, IVORY_DRAGON]);

        let p2 = common::player_mut(&mut game, Seat::Second);
        p2.board.clear();
        p2.board.push(common::make_unit(
            20,
            FIRE_LIZARD,
            CardKind::Follower,
            5,
            5,
            Keywords::NONE,
            1,
        ));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Ally(0))).unwrap();

        assert_eq!(game.player(Seat::First).board[0].life, 4);
        assert_eq!(game.player(Seat::Second).board[0].life, 2);
        assert_eq!(game.player(Seat::First).hand.len(), 1);
        assert_eq!(
            game.player(Seat::First).hand[0].card(),
            CardId::new(IVORY_DRAGON)
        );
    }
}

// (card:10543310) は相手のフォロワー1枚に2ダメージを2回。【覚醒】なら相手のリーダーにも2ダメージ。
#[test]
fn swaying_flower_overflow() {
    let db = card_db();

    // 1. PP最大値6: リーダーはダメージを受けない
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 2;
        p1.max_pp = 6;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10543310));

        let p2 = common::player_mut(&mut game, Seat::Second);
        p2.life = 20;
        p2.board.clear();
        p2.board.push(common::make_unit(
            20,
            FIRE_LIZARD,
            CardKind::Follower,
            5,
            5,
            Keywords::NONE,
            1,
        ));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.player(Seat::Second).board[0].life, 1); // 5 - 2 - 2
        assert_eq!(game.player(Seat::Second).life, 20);
    }

    // 2. PP最大値7: リーダーが2ダメージを受ける
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 2;
        p1.max_pp = 7;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10543310));

        let p2 = common::player_mut(&mut game, Seat::Second);
        p2.life = 20;
        p2.board.clear();
        p2.board.push(common::make_unit(
            20,
            FIRE_LIZARD,
            CardKind::Follower,
            5,
            5,
            Keywords::NONE,
            1,
        ));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.player(Seat::Second).board[0].life, 1); // 5 - 2 - 2
        assert_eq!(game.player(Seat::Second).life, 18);
    }
}

// (card:10442110) はPP最大値10なら【ファンファーレ】で進化。
// 進化すると相手のフォロワー全体へ3ダメージ [rule:evolve.when-evolved-any] [rule:evolve.counts-all]。
#[test]
fn ishmir_fanfare_and_evolved() {
    let db = card_db();

    // 1. PP最大値9: 進化しない
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 5;
        p1.max_pp = 9;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10442110));

        let p2 = common::player_mut(&mut game, Seat::Second);
        p2.board.clear();
        p2.board.push(common::make_unit(
            20,
            FIRE_LIZARD,
            CardKind::Follower,
            3,
            3,
            Keywords::NONE,
            1,
        ));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.player(Seat::First).board[0].atk, 5);
        assert_eq!(game.player(Seat::Second).board[0].life, 3);
    }

    // 2. PP最大値10: 7/6に進化し、相手のフォロワー全体へ3ダメージ
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 5;
        p1.max_pp = 10;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10442110));

        let p2 = common::player_mut(&mut game, Seat::Second);
        p2.board.clear();
        p2.board.push(common::make_unit(
            20,
            FIRE_LIZARD,
            CardKind::Follower,
            3,
            3,
            Keywords::NONE,
            1,
        ));
        p2.board.push(common::make_unit(
            21,
            FIRE_LIZARD,
            CardKind::Follower,
            5,
            5,
            Keywords::NONE,
            1,
        ));

        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let p1 = game.player(Seat::First);
        assert_eq!(p1.board[0].atk, 7);
        assert_eq!(p1.board[0].life, 6);

        let p2 = game.player(Seat::Second);
        assert_eq!(p2.board.len(), 1);
        assert_eq!(p2.board[0].life, 2); // 5 - 3
    }
}

// (card:10141310) は両方の盤面のフォロワーに5ダメージ。
#[test]
fn disaster_breath_hits_every_follower() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 6;
    p1.max_pp = 6;
    p1.hand.clear();
    p1.hand.push(common::make_hand_card(1, 10141310));
    p1.board.clear();
    p1.board.push(common::make_unit(
        10,
        FIRE_LIZARD,
        CardKind::Follower,
        6,
        6,
        Keywords::NONE,
        1,
    ));

    let p2 = common::player_mut(&mut game, Seat::Second);
    p2.board.clear();
    p2.board.push(common::make_unit(
        20,
        FIRE_LIZARD,
        CardKind::Follower,
        5,
        5,
        Keywords::NONE,
        1,
    ));

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    // 味方のフォロワーは体力6から1。
    assert_eq!(game.player(Seat::First).board.len(), 1);
    assert_eq!(game.player(Seat::First).board[0].life, 1);

    // 相手のフォロワーは体力5から破壊。
    assert_eq!(game.player(Seat::Second).board.len(), 0);
}

// (card:10842310) は相手のフォロワー1枚とリーダーへ4ダメージずつ。
#[test]
fn apocalyptic_makeup_hits_a_follower_and_the_leader() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 6;
    p1.max_pp = 6;
    p1.hand.clear();
    p1.hand.push(common::make_hand_card(1, 10842310));

    let p2 = common::player_mut(&mut game, Seat::Second);
    p2.life = 20;
    p2.board.clear();
    p2.board.push(common::make_unit(
        20,
        FIRE_LIZARD,
        CardKind::Follower,
        5,
        5,
        Keywords::NONE,
        1,
    ));

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    assert_eq!(game.player(Seat::Second).board[0].life, 1);
    assert_eq!(game.player(Seat::Second).life, 16);
}

// (card:10444110) は【威圧】を持ち、【ファンファーレ】と【進化時】で相手のフォロワー1枚に8ダメージ。
#[test]
fn wilnas_fanfare_and_evolve() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 7;
    p1.max_pp = 7;
    p1.turns_taken = 5;
    p1.ep = 1;
    p1.hand.clear();
    p1.hand.push(common::make_hand_card(1, 10444110));

    let p2 = common::player_mut(&mut game, Seat::Second);
    p2.board.clear();
    p2.board.push(common::make_unit(
        20,
        FIRE_LIZARD,
        CardKind::Follower,
        10,
        10,
        Keywords::NONE,
        1,
    ));

    // プレイで相手のフォロワーに8ダメージ
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    assert_eq!(game.player(Seat::Second).board[0].life, 2); // 10 - 8
    assert!(
        game.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::INTIMIDATE)
    );

    // 進化でさらに8ダメージを与えて破壊
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    assert_eq!(game.player(Seat::Second).board.len(), 0);
    assert_eq!(game.player(Seat::First).board[0].atk, 10); // 8 + 2
    assert_eq!(game.player(Seat::First).board[0].life, 8); // 6 + 2
}

// (card:10642120) はターン終了時に進化。進化すると相手のフォロワー全体とリーダーに3ダメージ。
#[test]
fn spike_dragon_turn_end_evolve() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.board.clear();
    p1.board.push(common::make_unit(
        1,
        10642120,
        CardKind::Follower,
        5,
        5,
        Keywords::NONE,
        1,
    ));

    let p2 = common::player_mut(&mut game, Seat::Second);
    p2.life = 20;
    p2.board.clear();
    p2.board.push(common::make_unit(
        2,
        FIRE_LIZARD,
        CardKind::Follower,
        4,
        4,
        Keywords::NONE,
        1,
    ));

    game.step(&db, Action::EndTurn).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board[0].atk, 7); // 5 + 2
    assert_eq!(p1.board[0].life, 7); // 5 + 2

    let p2 = game.player(Seat::Second);
    assert_eq!(p2.board[0].life, 1); // 4 - 3
    assert_eq!(p2.life, 17); // 20 - 3
}

// 《文面:10041310》
// 対象にできる相手のフォロワーがいなければプレイできない。【覚醒】なら4ダメージ。
#[test]
fn dragonewt_crush_legality_and_overflow_damage() {
    let db = card_db();

    // 1. 相手のフォロワーがいなければプレイできない
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 1;
        p1.max_pp = 1;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10041310));

        let actions = game.legal_actions(&db);
        assert!(!actions.contains(&Action::Play { hand: 0 }));
    }

    // 2. 相手がオーラ持ちの(card:10441110) だけならプレイできない
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 1;
        p1.max_pp = 1;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10041310));

        let p2 = common::player_mut(&mut game, Seat::Second);
        p2.board.clear();
        p2.board.push(common::make_unit(
            2,
            10441110,
            CardKind::Follower,
            3,
            3,
            Keywords::WARD | Keywords::AURA,
            1,
        ));

        let actions = game.legal_actions(&db);
        assert!(!actions.contains(&Action::Play { hand: 0 }));
    }

    // 3. 選べるフォロワーがいればプレイでき、PP最大値6では2ダメージ
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 6;
        p1.max_pp = 6;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10041310));

        let p2 = common::player_mut(&mut game, Seat::Second);
        p2.board.clear();
        p2.board.push(common::make_unit(
            2,
            FIRE_LIZARD,
            CardKind::Follower,
            5,
            5,
            Keywords::NONE,
            1,
        ));

        assert!(game.legal_actions(&db).contains(&Action::Play { hand: 0 }));
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

        assert_eq!(game.player(Seat::Second).board[0].life, 3); // 5 - 2 = 3
    }

    // 4. PP最大値7（【覚醒】）では4ダメージ
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 7;
        p1.max_pp = 7;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10041310));

        let p2 = common::player_mut(&mut game, Seat::Second);
        p2.board.clear();
        p2.board.push(common::make_unit(
            2,
            FIRE_LIZARD,
            CardKind::Follower,
            5,
            5,
            Keywords::NONE,
            1,
        ));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

        assert_eq!(game.player(Seat::Second).board[0].life, 1); // 5 - 4 = 1
    }
}

// 《文面:10041110》
// 相手に選べるフォロワーが無くてもプレイでき、【ファンファーレ】は何もしない。選ぶ段ではオーラを除く。
#[test]
fn fire_lizard_fanfare_and_choosing() {
    let db = card_db();

    // 1. 対象が無くてもプレイできる
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 2;
        p1.max_pp = 2;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, FIRE_LIZARD));

        assert!(game.legal_actions(&db).contains(&Action::Play { hand: 0 }));
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        // 【ファンファーレ】の対象選びは起きず、Phase::Main のまま
        assert_eq!(game.phase, Phase::Main(Seat::First));
        assert_eq!(game.player(Seat::First).board.len(), 1);
    }

    // 2. 選ぶ段: オーラは候補から除く
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 2;
        p1.max_pp = 2;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, FIRE_LIZARD));

        let p2 = common::player_mut(&mut game, Seat::Second);
        p2.board.clear();
        // 添え字0: オーラ持ちの(card:10441110)
        p2.board.push(common::make_unit(
            2,
            10441110,
            CardKind::Follower,
            3,
            3,
            Keywords::WARD | Keywords::AURA,
            1,
        ));
        // 添え字1: 通常のフォロワー
        p2.board.push(common::make_unit(
            3,
            FIRE_LIZARD,
            CardKind::Follower,
            2,
            2,
            Keywords::NONE,
            1,
        ));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        // 選べるのは Pick::Enemy(1) だけ。添え字0の(card:10441110) は選べない
        assert_eq!(
            game.legal_actions(&db),
            vec![Action::Choose(Pick::Enemy(1))]
        );

        game.step(&db, Action::Choose(Pick::Enemy(1))).unwrap();
        assert_eq!(game.phase, Phase::Main(Seat::First));
        assert_eq!(game.player(Seat::Second).board[1].life, 1); // 2 - 1 = 1
    }
}

// 《文面:10541110》
#[test]
fn spring_water_gatherer_evolve_vs_super_evolve() {
    let db = card_db();

    // 1. 進化: フォロワー1枚を選ぶ
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.turns_taken = 5;
        p1.ep = 1;
        p1.board.clear();
        p1.board.push(common::make_unit(
            1,
            10541110,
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
            FIRE_LIZARD,
            CardKind::Follower,
            5,
            5,
            Keywords::NONE,
            1,
        ));
        p2.board.push(common::make_unit(
            3,
            FIRE_LIZARD,
            CardKind::Follower,
            5,
            5,
            Keywords::NONE,
            1,
        ));

        game.step(&db, Action::Evolve { unit: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        let actions = game.legal_actions(&db);
        assert_eq!(actions.len(), 2);
        assert!(actions.contains(&Action::Choose(Pick::Enemy(0))));
        assert!(actions.contains(&Action::Choose(Pick::Enemy(1))));

        game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
        assert_eq!(game.phase, Phase::Main(Seat::First));

        // 選んだフォロワーは破壊され、選ばなかったフォロワーは残る
        assert_eq!(game.player(Seat::Second).board.len(), 1);
        assert_eq!(game.player(Seat::Second).board[0].life, 5);
    }

    // 2. 超進化: フォロワー2枚を選ぶ
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.turns_taken = 7;
        p1.sep = 1;
        p1.board.clear();
        p1.board.push(common::make_unit(
            1,
            10541110,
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
            FIRE_LIZARD,
            CardKind::Follower,
            5,
            5,
            Keywords::NONE,
            1,
        ));
        p2.board.push(common::make_unit(
            3,
            FIRE_LIZARD,
            CardKind::Follower,
            5,
            5,
            Keywords::NONE,
            1,
        ));

        game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));

        // 1枚目を選ぶ
        game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
        // 2枚目を選ぶ段が続く
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        assert_eq!(
            game.legal_actions(&db),
            vec![Action::Choose(Pick::Enemy(1))]
        );

        // 2枚目を選ぶ
        game.step(&db, Action::Choose(Pick::Enemy(1))).unwrap();
        assert_eq!(game.phase, Phase::Main(Seat::First));

        // 2枚とも5ダメージで破壊
        assert_eq!(game.player(Seat::Second).board.len(), 0);
    }
}

// 《文面:10042110》
#[test]
fn dragon_warrior_evolve_vs_super_evolve() {
    let db = card_db();

    // 1. 進化: フォロワー1枚を選ぶ
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.turns_taken = 5;
        p1.ep = 1;
        p1.board.clear();
        p1.board.push(common::make_unit(
            1,
            10042110,
            CardKind::Follower,
            4,
            5,
            Keywords::NONE,
            1,
        ));

        let p2 = common::player_mut(&mut game, Seat::Second);
        p2.board.clear();
        p2.board.push(common::make_unit(
            2,
            FIRE_LIZARD,
            CardKind::Follower,
            5,
            5,
            Keywords::NONE,
            1,
        ));
        p2.board.push(common::make_unit(
            3,
            FIRE_LIZARD,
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
        assert_eq!(game.player(Seat::Second).board[0].life, 1); // 5 - 4 = 1
        assert_eq!(game.player(Seat::Second).board[1].life, 5); // 変更なし
    }

    // 2. 超進化: 選ばずにすべてへダメージ
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.turns_taken = 7;
        p1.sep = 1;
        p1.board.clear();
        p1.board.push(common::make_unit(
            1,
            10042110,
            CardKind::Follower,
            4,
            5,
            Keywords::NONE,
            1,
        ));

        let p2 = common::player_mut(&mut game, Seat::Second);
        p2.board.clear();
        p2.board.push(common::make_unit(
            2,
            FIRE_LIZARD,
            CardKind::Follower,
            5,
            5,
            Keywords::NONE,
            1,
        ));
        p2.board.push(common::make_unit(
            3,
            FIRE_LIZARD,
            CardKind::Follower,
            5,
            5,
            Keywords::NONE,
            1,
        ));

        game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
        // Phase::Choosing には入らず、そのまま Main に戻る
        assert_eq!(game.phase, Phase::Main(Seat::First));
        assert_eq!(game.player(Seat::Second).board[0].life, 1); // 5 - 4 = 1
        assert_eq!(game.player(Seat::Second).board[1].life, 1); // 5 - 4 = 1
    }
}

// 《文面:10743310》
#[test]
fn torrent_of_black_flame_hits_all_enemies() {
    let db = card_db();
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 7;
    p1.max_pp = 7;
    p1.hand.clear();
    p1.hand.push(common::make_hand_card(1, 10743310));

    let p2 = common::player_mut(&mut game, Seat::Second);
    p2.board.clear();
    p2.board.push(common::make_unit(
        2,
        FIRE_LIZARD,
        CardKind::Follower,
        5,
        5,
        Keywords::NONE,
        1,
    ));
    p2.board.push(common::make_unit(
        3,
        FIRE_LIZARD,
        CardKind::Follower,
        5,
        5,
        Keywords::NONE,
        1,
    ));
    p2.life = 20;

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let p2 = game.player(Seat::Second);
    assert_eq!(p2.board.len(), 0); // 5ダメージで2枚とも破壊
    assert_eq!(p2.life, 17); // 20 - 3 = 17
}

// 《文面:10542110》
#[test]
fn iron_hammer_dragoon_fanfare() {
    let db = card_db();
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 8;
    p1.max_pp = 8;
    p1.hand.clear();
    p1.hand.push(common::make_hand_card(1, 10542110));

    let p2 = common::player_mut(&mut game, Seat::Second);
    p2.board.clear();
    p2.board.push(common::make_unit(
        2,
        FIRE_LIZARD,
        CardKind::Follower,
        7,
        7,
        Keywords::NONE,
        1,
    ));

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    assert_eq!(game.player(Seat::Second).board.len(), 0); // 7ダメージで破壊
    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 2);
    assert_eq!(p1.board[1].card, WINGED_DRAGON);
}

// 《文面:10041130》
#[test]
fn shark_soldier_fanfare_hits_the_leader() {
    let db = card_db();
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 8;
    p1.max_pp = 8;
    p1.hand.clear();
    p1.hand.push(common::make_hand_card(1, 10041130));

    common::player_mut(&mut game, Seat::Second).life = 20;

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::Second).life, 14); // 20 - 6 = 14
}

// (card:10344110) は【ファンファーレ】で2ダメージを3回。生き残るたびに相手のリーダーへ1ダメージ。
// 超進化で上限まで回復し、同じ3回をもう一度。
#[test]
fn contempt_successor_azurafrit_repeats_and_survives() {
    let db = common::card_db();
    let mut g = setup(&db, &[10344110], 9);
    common::player_mut(&mut g, Seat::Second).board = vec![follower(700, QUICKBLADER, 1, 20)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board[0].life, 1, "2 damage three times to 7 life");
    assert!(me.board[0].keywords.contains(Keywords::WARD), "ward");
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        14,
        "2 damage three times to the enemy follower"
    );
    assert_eq!(
        g.player(Seat::Second).life,
        17,
        "1 leader damage for each of the 3 survivals"
    );

    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    let me = g.player(Seat::First);
    // 【ファンファーレ】の2ダメージ3回で1になっていた体力は、超進化の+3/+3で4（上限10）になり、「上限まで回復」で10になる。
    // 超進化後は自分のターンなので、もう一度の2ダメージ3回は0。
    assert_eq!(me.board[0].life, 10, "healed to the maximum");
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        8,
        "2 damage three times on super evolve"
    );
}

// (card:10344110) の「2ダメージを3回」は、超進化したフォロワーには0ダメージを3回与える。
// ダメージを受けて生き残るたびに能力が働く [rule:damage.survived-repeat]。
#[test]
fn repeated_zero_damage_triggers_survived_each_time() {
    let db = common::card_db();
    let mut g = setup(&db, &[CONTEMPT_SUCCESSOR], 9);
    {
        let me = common::player_mut(&mut g, Seat::First);
        let mut u = follower(600, CONTEMPT_SUCCESSOR, 5, 10);
        u.evolution = Evolution::SuperEvolved;
        me.board = vec![u];
    }
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    // 新しく出た方も6点受けて1残り、2体が3回ずつ敵リーダーへ1点。
    assert_eq!(
        g.player(Seat::Second).life,
        14,
        "3 + 3 from the two survivors"
    );
}

// (card:90044320) は両方の盤面のフォロワーに1ダメージ。
#[test]
fn extreme_fang_hits_every_follower() {
    let db = common::card_db();
    let mut g = setup(&db, &[GARMIYU_FANG], 0);
    common::player_mut(&mut g, Seat::First).board = vec![follower(600, QUICKBLADER, 1, 5)];
    common::player_mut(&mut g, Seat::Second).board = vec![follower(700, QUICKBLADER, 1, 5)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).board[0].life, 4);
    assert_eq!(g.player(Seat::Second).board[0].life, 4);
}

// (card:10341110) の、ダメージを受けた後も場に残ったときの能力は、自分のターンに超進化で受けない0ダメージでも働く [rule:damage.survived] [rule:evolve.super-bonus]。
#[test]
fn contempt_affirmer_draws_on_zero_damage_to_a_super_evolved_follower() {
    let db = common::card_db();

    // 効果：(card:90044320) の1ダメージは、超進化しているので0になる。
    let mut g = setup(&db, &[GARMIYU_FANG], 0);
    {
        let deck = common::deck_cards(&mut g, PHILRAIN, 1);
        let me = common::player_mut(&mut g, Seat::First);
        let mut u = follower(600, CONTEMPT_AFFIRMER, 2, 5);
        u.evolution = Evolution::SuperEvolved;
        me.board = vec![u];
        me.deck = deck.into();
    }
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).board[0].life, 5, "the damage is 0");
    assert_eq!(
        hand_ids(&g, Seat::First),
        vec![PHILRAIN],
        "draws on 0 damage"
    );

    // 交戦：攻撃力0のフォロワーから受けるダメージも0になる。
    let mut g = setup(&db, &[], 0);
    {
        let deck = common::deck_cards(&mut g, PHILRAIN, 1);
        let me = common::player_mut(&mut g, Seat::First);
        let mut u = follower(600, CONTEMPT_AFFIRMER, 2, 5);
        u.evolution = Evolution::SuperEvolved;
        me.board = vec![u];
        me.deck = deck.into();
        common::player_mut(&mut g, Seat::Second).board = vec![follower(700, QUICKBLADER, 0, 30)];
    }
    attack(&db, &mut g, 0, Target::Follower(0));
    assert_eq!(
        hand_ids(&g, Seat::First),
        vec![PHILRAIN],
        "draws on the clash"
    );
}

// (card:10344110) の、ダメージを受けた後も場に残ったときの能力は、超進化で受けない0ダメージでも働く [rule:damage.survived]。
#[test]
fn contempt_successor_pings_on_zero_damage_to_a_super_evolved_follower() {
    let db = common::card_db();

    let mut g = setup(&db, &[GARMIYU_FANG], 0);
    {
        let me = common::player_mut(&mut g, Seat::First);
        let mut u = follower(600, CONTEMPT_SUCCESSOR, 5, 10);
        u.evolution = Evolution::SuperEvolved;
        me.board = vec![u];
    }
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).board[0].life, 10, "the damage is 0");
    assert_eq!(g.player(Seat::Second).life, 19, "1 damage on 0 damage");

    let mut g = setup(&db, &[], 0);
    {
        let me = common::player_mut(&mut g, Seat::First);
        let mut u = follower(600, CONTEMPT_SUCCESSOR, 5, 10);
        u.evolution = Evolution::SuperEvolved;
        me.board = vec![u];
        common::player_mut(&mut g, Seat::Second).board = vec![follower(700, QUICKBLADER, 0, 30)];
    }
    attack(&db, &mut g, 0, Target::Follower(0));
    assert_eq!(g.player(Seat::Second).life, 19, "1 damage on the clash");
}

// (card:10344120) の、ダメージを受けた後も場に残ったときの能力は、超進化で受けない0ダメージでも働く [rule:damage.survived]。
#[test]
fn extreme_manifestation_pings_on_zero_damage_to_a_super_evolved_follower() {
    let db = common::card_db();

    let mut g = setup(&db, &[GARMIYU_FANG], 0);
    {
        let me = common::player_mut(&mut g, Seat::First);
        let mut u = follower(600, GARMIYU, 5, 10);
        u.evolution = Evolution::SuperEvolved;
        me.board = vec![u];
        common::player_mut(&mut g, Seat::Second).board = vec![follower(700, QUICKBLADER, 1, 30)];
    }
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).board[0].life, 10, "the damage is 0");
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        26,
        "1 from the fang and 3 from the trigger"
    );

    let mut g = setup(&db, &[], 0);
    {
        let me = common::player_mut(&mut g, Seat::First);
        let mut u = follower(600, GARMIYU, 5, 10);
        u.evolution = Evolution::SuperEvolved;
        me.board = vec![u];
        common::player_mut(&mut g, Seat::Second).board = vec![follower(700, QUICKBLADER, 0, 30)];
    }
    attack(&db, &mut g, 0, Target::Follower(0));
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        22,
        "5 from the attack and 3 from the trigger"
    );
}

// (card:10344122) は、味方のフォロワーが超進化で受けない0ダメージでも働く [rule:damage.survived]。
#[test]
fn garmiyu_crest_adds_the_fang_on_zero_damage_to_a_super_evolved_follower() {
    let db = common::card_db();

    let mut g = setup(&db, &[GARMIYU_FANG], 0);
    {
        let me = common::player_mut(&mut g, Seat::First);
        let mut u = follower(600, QUICKBLADER, 1, 5);
        u.evolution = Evolution::SuperEvolved;
        me.board = vec![u];
        hold(&mut g, Seat::First, GARMIYU_CREST, None);
    }
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        hand_ids(&g, Seat::First)
            .iter()
            .filter(|&&c| c == GARMIYU_FANG)
            .count(),
        1,
        "the crest adds a fang on 0 damage"
    );

    let mut g = setup(&db, &[], 0);
    {
        let me = common::player_mut(&mut g, Seat::First);
        let mut u = follower(600, QUICKBLADER, 1, 5);
        u.evolution = Evolution::SuperEvolved;
        me.board = vec![u];
        common::player_mut(&mut g, Seat::Second).board = vec![follower(700, QUICKBLADER, 0, 30)];
        hold(&mut g, Seat::First, GARMIYU_CREST, None);
    }
    attack(&db, &mut g, 0, Target::Follower(0));
    assert_eq!(
        hand_ids(&g, Seat::First)
            .iter()
            .filter(|&&c| c == GARMIYU_FANG)
            .count(),
        1,
        "the crest adds a fang on the clash"
    );
}

// (card:10244110) は【覚醒】なら(card:90044310) を手札に加え、【進化時】に相手のフォロワーすべてへ1ダメージ。
#[test]
fn silver_ice_dragon_girl_philrain_needs_awakening() {
    let db = common::card_db();

    let mut g = setup(&db, &[PHILRAIN], 7);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(hand_ids(&g, Seat::First), vec![FROST_BREATH], "overflow");
    assert!(
        g.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::BANE),
        "bane"
    );
    common::player_mut(&mut g, Seat::Second).board = vec![
        follower(700, QUICKBLADER, 1, 5),
        follower(701, QUICKBLADER, 1, 5),
    ];
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    let opp = g.player(Seat::Second);
    assert!(
        opp.board.iter().all(|u| u.life == 4),
        "1 damage to every enemy follower"
    );

    let mut g = setup(&db, &[PHILRAIN], 6);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(hand_ids(&g, Seat::First).is_empty(), "not overflow");
}

#[test]
fn irantsa_end_of_turn_depends_on_evolution() {
    let db = card_db();
    // 進化前: 相手のフォロワー2枚に8ダメージ、8回復。
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.board = vec![unit(&db, 1, IRANTSA)];
    p1.life = 10;
    common::player_mut(&mut game, Seat::Second).board =
        vec![unit(&db, 900, QUICKBLADER), unit(&db, 901, QUICKBLADER)];
    let enemy_life = game.player(Seat::Second).life;
    game.step(&db, Action::EndTurn).unwrap();
    assert!(game.player(Seat::Second).board.is_empty());
    assert_eq!(game.player(Seat::First).life, 18);
    assert_eq!(game.player(Seat::Second).life, enemy_life);

    // 進化後: リーダーに8ダメージ。
    let mut game = common::init_game(&db);
    let mut u = unit(&db, 1, IRANTSA);
    u.evolution = Evolution::Evolved;
    common::player_mut(&mut game, Seat::First).board = vec![u];
    let enemy_life = game.player(Seat::Second).life;
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(game.player(Seat::Second).life, enemy_life - 8);
}

/// 《文面:10843310》
#[test]
fn fox_fire_returns_a_copy_to_the_deck_and_draws_on_overflow() {
    use cardsim_core::{Action, Pick, Seat};
    let db = card_db();
    for (pp, drew) in [(6, 0), (7, 1)] {
        let mut game = setup(&db, &[10843310], pp);
        let deck = game.player(Seat::First).deck.len();
        let life = game.player(Seat::Second).life;
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        game.step(&db, Action::Choose(Pick::EnemyLeader)).unwrap();
        assert_eq!(game.player(Seat::Second).life, life - 1);
        assert_eq!(game.player(Seat::First).deck.len(), deck + 1 - drew);
        assert_eq!(game.player(Seat::First).hand.len(), drew);
    }
}

/// 《文面:10543110》
#[test]
fn ruin_genocider_banishes_odd_costs_and_splits_the_count() {
    use cardsim_core::{Action, Seat};
    let db = card_db();
    let mut game = setup(&db, &[], 10);
    // コスト1とコスト2。
    common::set_deck(
        &mut game,
        Seat::First,
        &[10021110, 10021110, 10021110, 10001110],
    );
    let p = common::player_mut(&mut game, Seat::First);
    p.board = vec![unit(&db, 700, 10543110)];
    p.sep = 1;
    p.turns_taken = 10;
    common::player_mut(&mut game, Seat::Second).board =
        vec![follower(900, 10021110, 1, 2), follower(901, 10021110, 1, 5)];
    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).deck.len(), 1);
    assert_eq!(game.player(Seat::First).banished.len(), 3);
    let enemy = &game.player(Seat::Second).board;
    assert_eq!(enemy.len(), 1);
    assert_eq!(enemy[0].life, 4, "2 to the first, the last takes the rest");
}

/// 《文面:11041120》
///
/// 【エンハンス】なしでは3ダメージ1回、7PPでは3回になり、これは+5/+5する。
#[test]
fn icicle_lizard_repeats_three_times_and_grows_with_enhance() {
    let db = card_db();

    let mut game = setup(&db, &[ICICLE_LIZARD], 3);
    align_turns(&mut game, 3);
    assert_eq!(
        game.player(Seat::First).turns_taken,
        3,
        "the board is a real turn"
    );
    common::player_mut(&mut game, Seat::Second).board =
        vec![follower(900, common::QUICKBLADER, 1, 10)];
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::Second).board[0].life, 7, "3 damage once");
    assert_eq!(
        (
            game.player(Seat::First).board[0].atk,
            game.player(Seat::First).board[0].life
        ),
        (2, 2)
    );

    // 3ダメージ3回。
    // 体力3を4体置くと、どの乱数の結果でも1回に1体ずつ死に、無傷の1体が残る。
    // 2回なら2体、4回なら0体、9ダメージを1回にまとめると3体が残る。
    for seed in 1..=8u64 {
        let mut game = setup(&db, &[ICICLE_LIZARD], 7);
        align_turns(&mut game, 7);
        assert_eq!(
            game.player(Seat::First).turns_taken,
            7,
            "seed {seed}: the board is a real turn"
        );
        common::player_mut(&mut game, Seat::Second).board = vec![
            follower(900, common::QUICKBLADER, 1, 3),
            follower(901, common::QUICKBLADER, 1, 3),
            follower(902, common::QUICKBLADER, 1, 3),
            follower(903, common::QUICKBLADER, 1, 3),
        ];
        game.detach_with_seed(seed);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let enemy = &game.player(Seat::Second).board;
        assert_eq!(
            enemy.len(),
            1,
            "seed {seed}: three of the four 3-life followers die"
        );
        assert_eq!(enemy[0].life, 3, "seed {seed}: the survivor is not hit");
        assert_eq!(
            (
                game.player(Seat::First).board[0].atk,
                game.player(Seat::First).board[0].life
            ),
            (7, 7),
            "enhanced: +5/+5"
        );
    }
}

/// 《文面:11044110》
///
/// デッキの低コストを消滅させ、手札の証拠アミュレットを捨て、捨てた枚数だけ8ダメージを繰り返す。
#[test]
fn lightoff_banishes_low_costs_discards_clues_and_hits_for_each() {
    let db = card_db();
    // 8ダメージを2回。
    // 体力8を3体置くと、どの乱数の結果でも2体が死に、無傷の1体が残る。
    // 1回や3回なら残る数が変わり、16ダメージを1回にまとめると2体が残る。
    for seed in 1..=8u64 {
        let mut game = setup(
            &db,
            &[OBLIVIATION_LIGHTOFF, CLUE, CLUE, common::QUICKBLADER],
            10,
        );
        align_turns(&mut game, 10);
        common::set_deck(&mut game, Seat::First, &[common::QUICKBLADER, 10544110]);
        common::player_mut(&mut game, Seat::Second).board = vec![
            follower(900, common::QUICKBLADER, 1, 8),
            follower(901, common::QUICKBLADER, 1, 8),
            follower(902, common::QUICKBLADER, 1, 8),
        ];
        game.detach_with_seed(seed);

        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let me = game.player(Seat::First);
        assert_eq!(
            common::deck_ids(&me.deck),
            vec![10544110],
            "seed {seed}: only the original cost above 4 stays"
        );
        assert_eq!(me.banished.len(), 1, "seed {seed}");
        assert_eq!(
            hand_ids(&game, Seat::First),
            vec![common::QUICKBLADER],
            "seed {seed}"
        );
        assert_eq!(me.cemetery, 2, "seed {seed}: the two clues were discarded");
        let enemy = &game.player(Seat::Second).board;
        assert_eq!(
            enemy.len(),
            1,
            "seed {seed}: two of the three 8-life followers die"
        );
        assert_eq!(enemy[0].life, 8, "seed {seed}: the survivor is not hit");
    }
}

/// 《文面:11044120》
///
/// 相手リーダーの減った体力だけを割りふる [rule:damage.x-leader-missing-life]。
#[test]
fn gilva_distributes_the_life_the_enemy_leader_has_lost() {
    let db = card_db();
    let mut game = setup(&db, &[DRAGONIC_FEAR_GILVA], 6);
    align_turns(&mut game, 6);
    assert_eq!(
        game.player(Seat::First).turns_taken,
        6,
        "the board is a real turn"
    );
    let opp = common::player_mut(&mut game, Seat::Second);
    opp.life = 12;
    opp.max_life = 20;
    // X = 8。
    // 8より大きい体力のフォロワーに8ダメージが入り、残りが見える。
    // Xを小さい固定値にすると、残りの体力が変わる。
    opp.board = vec![follower(900, common::QUICKBLADER, 1, 12)];

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let enemy = &game.player(Seat::Second).board;
    assert_eq!(enemy.len(), 1);
    assert_eq!(enemy[0].life, 4, "12 life minus X = 8");
}

/// 《カードQ&A:11044120》：相手のリーダーの最大値と体力がともに20なら、Xは0で、相手の場のフォロワーにダメージを割りふらない [rule:damage.x-leader-missing-life]。
/// 【超進化時】は【疾走】と【守護】を与える。
#[test]
fn gilva_distributes_nothing_when_the_enemy_leader_is_unhurt_and_gains_storm_and_ward() {
    let db = card_db();
    // 先攻の超進化はターン7から。最大PP7・ターン7の盤面にする。
    let mut game = setup(&db, &[DRAGONIC_FEAR_GILVA], 7);
    align_turns(&mut game, 7);
    common::player_mut(&mut game, Seat::Second).board = vec![
        follower(900, common::QUICKBLADER, 1, 10),
        follower(901, common::QUICKBLADER, 1, 10),
    ];
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let opp = game.player(Seat::Second);
    assert_eq!(
        opp.board.iter().map(|u| u.life).collect::<Vec<_>>(),
        vec![10, 10],
        "X = 0: nothing is distributed"
    );
    assert_eq!(opp.life, 20, "the leader takes no damage either");

    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    let gilva = &game.player(Seat::First).board[0];
    assert!(gilva.keywords.contains(Keywords::STORM));
    assert!(gilva.keywords.contains(Keywords::WARD));
}

/// (card:10341110) が進化前の(card:10001120) を攻撃する。
/// 交戦で受けるダメージが0でもドラゴン・フォロワーを引く《カードQ&A:10341110#1》。
#[test]
fn contempt_affirmer_draws_after_attacking_belen_angel_real() {
    let db = card_db();
    let mut g = setup(&db, &[], 0);
    common::set_deck(&mut g, Seat::First, &[PHILRAIN]);
    common::player_mut(&mut g, Seat::First).board = vec![follower(600, CONTEMPT_AFFIRMER, 2, 2)];
    common::player_mut(&mut g, Seat::Second).board = vec![follower(700, 10001120, 0, 2)];
    attack(&db, &mut g, 0, Target::Follower(0));
    assert_eq!(g.player(Seat::First).board[0].life, 2, "took 0 damage");
    assert_eq!(hand_ids(&g, Seat::First), vec![PHILRAIN]);
}

/// (card:10341110) を超進化させて(card:10001130) を攻撃し、0ダメージで残るとドラゴン・フォロワーを引く《カードQ&A:10341110#2》。
#[test]
fn contempt_affirmer_draws_after_a_super_evolved_attack_on_goliath() {
    let db = card_db();
    let mut g = setup(&db, &[], 0);
    common::set_deck(&mut g, Seat::First, &[PHILRAIN]);
    let mut affirmer = follower(600, CONTEMPT_AFFIRMER, 5, 5);
    affirmer.evolution = Evolution::SuperEvolved;
    common::player_mut(&mut g, Seat::First).board = vec![affirmer];
    common::player_mut(&mut g, Seat::Second).board = vec![follower(700, GOLIATH, 4, 5)];
    attack(&db, &mut g, 0, Target::Follower(0));
    assert_eq!(
        g.player(Seat::First).board[0].life,
        5,
        "the super evolved follower takes 0 damage"
    );
    assert_eq!(hand_ids(&g, Seat::First), vec![PHILRAIN]);
}

/// (card:10344110) が進化前の(card:10001120) を攻撃し、0ダメージで残ると相手のリーダーに1ダメージ《カードQ&A:10344110#1》。
#[test]
fn contempt_successor_pings_after_attacking_belen_angel_real() {
    let db = card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![follower(600, CONTEMPT_SUCCESSOR, 5, 7)];
    common::player_mut(&mut g, Seat::Second).board = vec![follower(700, 10001120, 0, 2)];
    attack(&db, &mut g, 0, Target::Follower(0));
    assert_eq!(g.player(Seat::First).board[0].life, 7, "took 0 damage");
    assert_eq!(g.player(Seat::Second).life, 19);
}

/// (card:10344110) を超進化させて(card:90004120) を攻撃し、0ダメージで残ると相手のリーダーに1ダメージ《カードQ&A:10344110#2》。
/// (card:90004120) は体力5で残るので、ぶっとびによる1ダメージは入らない。
#[test]
fn contempt_successor_pings_after_a_super_evolved_attack_on_satans_servant() {
    let db = card_db();
    let mut g = setup(&db, &[], 0);
    let mut successor = follower(600, CONTEMPT_SUCCESSOR, 8, 10);
    successor.evolution = Evolution::SuperEvolved;
    common::player_mut(&mut g, Seat::First).board = vec![successor];
    common::player_mut(&mut g, Seat::Second).board = vec![follower(700, 90004120, 13, 13)];
    attack(&db, &mut g, 0, Target::Follower(0));
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 1, "Satan's Servant survives the attack");
    assert_eq!(opp.board[0].life, 5, "13 life minus 8 attack = 5");
    assert_eq!(
        g.player(Seat::First).board[0].life,
        10,
        "the super evolved follower takes 0 damage"
    );
    assert_eq!(
        opp.life, 19,
        "1 damage from the survived-damage ability only"
    );
}

/// (card:10314112) を持つ状態で(card:10344110) をプレイする。
/// 【ファンファーレ】で体力1になった後にクレストで体力0になり、破壊されるので生き残ったときの能力は働かない《カードQ&A:10344110#3》。
#[test]
fn contempt_successor_does_not_ping_when_the_kururu_crest_finishes_it() {
    let db = card_db();
    let mut g = setup(&db, &[CONTEMPT_SUCCESSOR], 9);
    let kururu_crest = 10314112;
    hold(&mut g, Seat::First, kururu_crest, Some(2));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert!(me.board.is_empty(), "the crest's -1/-1 destroys it");
    assert_eq!(
        g.player(Seat::Second).life,
        20,
        "the survived-damage ability does not work"
    );
}

/// (card:10344120) が進化前の(card:10001120) を攻撃する。
/// 受けたダメージが0でも、生き残ったときの能力は働く《カードQ&A:10344120#1》。
#[test]
fn extreme_manifestation_damages_after_attacking_belen_angel_real() {
    let db = card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![follower(600, GARMIYU, 5, 5)];
    common::player_mut(&mut g, Seat::Second).board = vec![follower(700, 10001120, 0, 2)];
    let moments = g
        .step_recording(
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Follower(0),
            },
        )
        .unwrap();
    assert!(g.player(Seat::Second).board.is_empty());
    assert_eq!(g.player(Seat::First).board[0].life, 5, "took 0 damage");
    assert!(
        moments.iter().any(|m| matches!(
            m.event,
            cardsim_core::ViewEvent::AbilityFired { card, .. } if card == CardId::new(GARMIYU)
        )),
        "the survived-damage ability works"
    );
}

/// (card:10344120) を超進化させて(card:10001130) を攻撃する。
/// 受けたダメージが0でも、生き残ったときの能力は働く《カードQ&A:10344120#2》。
#[test]
fn extreme_manifestation_damages_after_a_super_evolved_attack_on_goliath() {
    let db = card_db();
    let mut g = setup(&db, &[], 0);
    let mut garmiyu = follower(600, GARMIYU, 8, 8);
    garmiyu.evolution = Evolution::SuperEvolved;
    common::player_mut(&mut g, Seat::First).board = vec![garmiyu];
    common::player_mut(&mut g, Seat::Second).board = vec![follower(700, GOLIATH, 4, 5)];
    let moments = g
        .step_recording(
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Follower(0),
            },
        )
        .unwrap();
    let opp = g.player(Seat::Second);
    assert!(opp.board.is_empty());
    assert_eq!(opp.life, 19, "1 damage from the super evolution knockout");
    assert_eq!(g.player(Seat::First).board[0].life, 8, "took 0 damage");
    assert!(
        moments.iter().any(|m| matches!(
            m.event,
            cardsim_core::ViewEvent::AbilityFired { card, .. } if card == CardId::new(GARMIYU)
        )),
        "the survived-damage ability works"
    );
}

/// (card:10344120) が進化前の(card:10001120) を攻撃する。
/// 受けたダメージが0でも(card:10344122) の効果で(card:90044320) が手札に加わる《カードQ&A:10344120#3》。
#[test]
fn extreme_manifestation_crest_adds_a_fang_after_attacking_belen_angel_real() {
    let db = card_db();
    let mut g = setup(&db, &[], 0);
    hold(&mut g, Seat::First, GARMIYU_CREST, None);
    common::player_mut(&mut g, Seat::First).board = vec![follower(600, GARMIYU, 5, 5)];
    common::player_mut(&mut g, Seat::Second).board = vec![follower(700, 10001120, 0, 2)];
    attack(&db, &mut g, 0, Target::Follower(0));
    let fangs = hand_ids(&g, Seat::First)
        .iter()
        .filter(|&&c| c == GARMIYU_FANG)
        .count();
    assert_eq!(fangs, 1, "the crest adds a fang for the survived damage");
}

/// ダメージを受けて残ったフォロワー自身の能力はクレストの見張りより先に働く [rule:resolve.subject-first]。
/// 「ダメージを受けて破壊されなかったとき」の定義は [rule:damage.survived]。
#[test]
fn survived_damage_runs_own_ability_before_the_crest_watcher() {
    let db = card_db();
    let mut g = setup(&db, &[], 0);
    hold(&mut g, Seat::First, GARMIYU_CREST, None);
    common::player_mut(&mut g, Seat::First).board = vec![follower(600, GARMIYU, 5, 5)];
    common::player_mut(&mut g, Seat::Second).board = vec![follower(700, QUICKBLADER, 1, 10)];
    let moments = g
        .step_recording(
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Follower(0),
            },
        )
        .expect("the attack succeeds");
    let fired: Vec<u32> = moments
        .iter()
        .filter_map(|m| match m.event {
            cardsim_core::ViewEvent::AbilityFired { card, .. } => Some(card.raw()),
            _ => None,
        })
        .collect();
    assert_eq!(
        fired,
        vec![GARMIYU, GARMIYU_CREST],
        "the follower's own ability, then the crest watcher"
    );
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 1);
    assert_eq!(
        opp.board[0].life, 2,
        "5 combat + 3 from the survived-damage ability"
    );
    assert_eq!(hand_ids(&g, Seat::First), vec![GARMIYU_FANG]);
}

/// 2体が同時にダメージを受けて残った場合、1体目の能力と見張りを処理してから2体目の能力と見張りを処理する。
/// 各フォロワー自身の能力を、そのフォロワーが受けたダメージを見張る段より先に積む [rule:resolve.subject-first]。
/// 「ダメージを受けて破壊されなかったとき」の定義は [rule:damage.survived]。
#[test]
fn two_surviving_followers_run_each_own_ability_before_its_crest_watcher() {
    let db = card_db();
    let mut g = setup(&db, &[GARMIYU_FANG], 0);
    hold(&mut g, Seat::First, GARMIYU_CREST, None);
    let crest = g.player(Seat::First).leader_area.crests[0].id;
    common::player_mut(&mut g, Seat::First).board =
        vec![follower(600, GARMIYU, 5, 5), follower(601, GARMIYU, 5, 5)];
    common::player_mut(&mut g, Seat::Second).board = vec![follower(700, QUICKBLADER, 1, 10)];
    let moments = g
        .step_recording(&db, Action::Play { hand: 0 })
        .expect("the spell damages every follower");
    let fired: Vec<(u32, Option<cardsim_core::InstanceId>)> = moments
        .iter()
        .filter_map(|m| match m.event {
            cardsim_core::ViewEvent::AbilityFired { card, source, .. }
                if card.raw() == GARMIYU || card.raw() == GARMIYU_CREST =>
            {
                Some((card.raw(), source))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        fired,
        vec![
            (GARMIYU, Some(test_id(600))),
            (GARMIYU_CREST, Some(crest)),
            (GARMIYU, Some(test_id(601))),
            (GARMIYU_CREST, Some(crest)),
        ],
        "each follower's own ability, then its watcher"
    );
    for unit in &g.player(Seat::First).board {
        assert_eq!(unit.life, 4, "both followers survived the 1 damage");
    }
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 1);
    assert_eq!(
        opp.board[0].life, 3,
        "1 from the spell and 3 + 3 from the two abilities"
    );
    assert_eq!(hand_ids(&g, Seat::First), vec![GARMIYU_FANG]);
}

// (card:11141110) は相手のフォロワー2枚に9ダメージを与えてから2枚を引く。選ばなかったフォロワーは無傷。
#[test]
fn frost_dragon_deals_9_to_two_and_draws_2() {
    let db = card_db();
    let mut g = setup(&db, &[], 9);
    common::player_mut(&mut g, Seat::Second).board = [9, 10, 5]
        .iter()
        .enumerate()
        .map(|(i, &life)| follower(900 + i as u32, QUICKBLADER, 1, life))
        .collect();
    let deck_before = g.player(Seat::First).deck.len();
    play(&db, &mut g, Seat::First, FROST_DRAGON, 9);
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(1))).unwrap();
    let enemy: Vec<i32> = g
        .player(Seat::Second)
        .board
        .iter()
        .map(|u| u.life)
        .collect();
    assert_eq!(enemy, vec![1, 5]);
    assert_eq!(g.player(Seat::First).hand.len(), 2);
    assert_eq!(g.player(Seat::First).deck.len(), deck_before - 2);
    assert!(
        g.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::WARD)
    );
}

// 選べる相手のフォロワーが1枚でもプレイでき、2枚を引く [rule:choose.not-enough]。
#[test]
fn frost_dragon_draws_with_a_single_target() {
    let db = card_db();
    let mut g = setup(&db, &[], 9);
    enemy_follower(&mut g, 1, 3, Keywords::NONE);
    play(&db, &mut g, Seat::First, FROST_DRAGON, 9);
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert!(g.player(Seat::Second).board.is_empty());
    assert_eq!(g.player(Seat::First).hand.len(), 2);
}

// (card:11142310) は(card:90041120) を出し、相手のフォロワーとリーダー全員に5ダメージを与える。
// 自分のフォロワーとリーダーは無傷。
#[test]
fn fierce_landing_summons_and_hits_every_enemy() {
    let db = card_db();
    let mut g = setup(&db, &[], 10);
    common::player_mut(&mut g, Seat::First).board = vec![follower(1, QUICKBLADER, 1, 5)];
    common::player_mut(&mut g, Seat::Second).board = vec![
        follower(900, QUICKBLADER, 1, 6),
        follower(901, QUICKBLADER, 1, 5),
    ];
    let enemy_life = g.player(Seat::Second).life;
    let own_life = g.player(Seat::First).life;
    play(&db, &mut g, Seat::First, FIERCE_LANDING, 10);
    assert_eq!(
        board_ids(&g, Seat::First),
        vec![QUICKBLADER, WINGED_DRAGON.raw()]
    );
    assert_eq!(g.player(Seat::First).board[0].life, 5);
    let enemy: Vec<i32> = g
        .player(Seat::Second)
        .board
        .iter()
        .map(|u| u.life)
        .collect();
    assert_eq!(enemy, vec![1]);
    assert_eq!(g.player(Seat::Second).life, enemy_life - 5);
    assert_eq!(g.player(Seat::First).life, own_life);
}

/// 手札がこのカードだけなら捨てるカードは無いが【ファンファーレ】は働き、Xを0としてダメージを与える 《カードQ&A:10144110#1》。
#[test]
fn burnite_alone_in_hand_deals_zero_damage_to_every_enemy_follower() {
    let db = card_db();
    let mut game = setup(&db, &[10144110], 7);
    common::player_mut(&mut game, Seat::Second).board = vec![
        follower(900, QUICKBLADER, 1, 3),
        follower(901, QUICKBLADER, 1, 3),
    ];
    let ids: Vec<_> = game
        .player(Seat::Second)
        .board
        .iter()
        .map(|u| u.id)
        .collect();
    let cemetery = game.player(Seat::First).cemetery;
    let moments = game.step_recording(&db, Action::Play { hand: 0 }).unwrap();
    let damaged: Vec<_> = moments
        .iter()
        .filter_map(|m| match m.event {
            cardsim_core::ViewEvent::UnitDamaged { unit, amount } => Some((unit, amount)),
            _ => None,
        })
        .collect();
    assert_eq!(damaged, vec![(ids[0], 0), (ids[1], 0)]);
    assert_eq!(game.player(Seat::First).cemetery, cemetery);
}
