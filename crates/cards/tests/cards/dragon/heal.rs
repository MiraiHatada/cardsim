//! リーダーとフォロワーの回復。

use super::*;
use crate::common;

// (card:10742120) はPP最大値10なら【ファンファーレ】で進化。ターン終了時にリーダーを1回復し、進化後なら2回復。
#[test]
fn dragonic_server_evolve_and_turn_end_heal() {
    let db = card_db();

    // 1. PP最大値9: 進化せず、ターン終了時に1回復
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 2;
        p1.max_pp = 9;
        p1.life = 15;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10742120));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.board[0].atk, 1);
        assert_eq!(p1.board[0].life, 3);

        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(game.player(Seat::First).life, 16);
    }

    // 2. PP最大値10: 進化し、ターン終了時に2回復
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 2;
        p1.max_pp = 10;
        p1.life = 15;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10742120));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.board[0].atk, 3); // 1 + 2
        assert_eq!(p1.board[0].life, 5); // 3 + 2

        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(game.player(Seat::First).life, 17);
    }
}

// (card:10742310) はリーダーを3回復し、覚醒していれば1枚引く。
#[test]
fn scorching_dragon_nap_heals_three_and_draws_when_overflow() {
    let db = card_db();

    // 1. PP最大値6: 3回復し、引かない
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 3;
        p1.max_pp = 6;
        p1.life = 15;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10742310));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.life, 18);
        assert_eq!(p1.hand.len(), 0);
    }

    // 2. PP最大値7: 3回復し、1枚引く
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 3;
        p1.max_pp = 7;
        p1.life = 15;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10742310));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.life, 18);
        assert_eq!(p1.hand.len(), 1);
    }
}

// (card:10141150) は【覚醒】なら【ファンファーレ】でリーダーを4回復。
#[test]
fn white_scale_messenger_fanfare() {
    let db = card_db();

    // 1. PP最大値6: 回復しない
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 4;
        p1.max_pp = 6;
        p1.life = 15;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10141150));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.player(Seat::First).life, 15);
    }

    // 2. PP最大値7: 4回復
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 4;
        p1.max_pp = 7;
        p1.life = 15;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10141150));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.player(Seat::First).life, 19);
    }
}

// (card:10942120) は【ファンファーレ】でリーダーを3回復し、PPも3回復する。進化すると味方の他のフォロワー1枚を+3/+3。
#[test]
fn dragonewt_butler_fanfare_and_evolve() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 8;
    p1.max_pp = 8;
    p1.turns_taken = 5;
    p1.ep = 1;
    p1.life = 15;
    p1.hand.clear();
    p1.hand.push(common::make_hand_card(1, 10942120));
    p1.board.clear();
    p1.board.push(common::make_unit(
        10,
        FIRE_LIZARD,
        CardKind::Follower,
        2,
        2,
        Keywords::NONE,
        1,
    ));

    // プレイで18まで回復し、PPは8 - 8 + 3 = 3。
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.life, 18);
    assert_eq!(p1.pp, 3);
    assert_eq!(p1.board.len(), 2);

    // ユニット1の(card:10942120) を進化し、Pick::Ally(0) を選ぶ
    game.step(&db, Action::Evolve { unit: 1 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Ally(0))).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board[0].atk, 5); // 2 + 3
    assert_eq!(p1.board[0].life, 5); // 2 + 3
    assert_eq!(p1.board[1].atk, 8); // 6 + 2
    assert_eq!(p1.board[1].life, 11); // 9 + 2
}

// (card:10541120) は自分の【ファンファーレ】で出した(card:90041130) が場に出たとき2回復する。
#[test]
fn shizuku_heals_on_its_own_orca() {
    let db = card_db();
    let mut game = common::init_game(&db);
    common::player_mut(&mut game, Seat::First).life = 10;
    play(&db, &mut game, Seat::First, SHIZUKU, 6);
    assert_eq!(game.player(Seat::First).life, 12);
}

#[test]
fn disdain_supplicant_heals_itself_and_the_leader() {
    let db = card_db();
    let def = db.get(CardId::new(DISDAIN_SUPPLICANT));
    assert!(def.keywords.contains(Keywords::RUSH));
    assert!(def.keywords.contains(Keywords::WARD));

    // 体力2/5からターン終了時に上限まで回復し、回復した3だけリーダーを回復。
    let mut game = common::init_game(&db);
    let mut supplicant = common::make_unit(
        10,
        DISDAIN_SUPPLICANT,
        CardKind::Follower,
        def.atk,
        def.life,
        def.keywords,
        0,
    );
    supplicant.life = def.life - 3;
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.life = 14;
    p1.board = vec![supplicant];

    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(game.player(Seat::First).board[0].life, def.life);
    assert_eq!(game.player(Seat::First).life, 17);

    // 無傷のときはリーダーの回復は0。
    game.step(&db, Action::EndTurn).unwrap();
    common::player_mut(&mut game, Seat::First).life = 14;
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(game.player(Seat::First).board[0].life, def.life);
    assert_eq!(game.player(Seat::First).life, 14);
}

/// 《文面:11041310》
///
/// ドローと1回復。PP最大値が7以上なら最大値も+1する。
#[test]
fn water_dragon_blessing_draws_heals_and_boosts_max_pp_when_awakened() {
    let db = card_db();

    let mut game = setup(&db, &[WATER_DRAGON_BLESSING], 3);
    common::set_deck(&mut game, Seat::First, &[common::QUICKBLADER]);
    common::player_mut(&mut game, Seat::First).life = 15;
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(hand_ids(&game, Seat::First), vec![common::QUICKBLADER]);
    assert_eq!(game.player(Seat::First).life, 16);
    assert_eq!(game.player(Seat::First).max_pp, 3);

    let mut game = setup(&db, &[WATER_DRAGON_BLESSING], 7);
    common::set_deck(&mut game, Seat::First, &[common::QUICKBLADER]);
    common::player_mut(&mut game, Seat::First).life = 15;
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).life, 16);
    assert_eq!(game.player(Seat::First).max_pp, 8, "awakened: +1 max PP");
}
