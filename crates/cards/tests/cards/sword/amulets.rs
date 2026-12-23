//! アミュレット：【カウントダウン】と【アクト】。

use super::*;
use crate::common;
use crate::common::card_db;

// (card:10022210)：出たフォロワーを強化し、自分のターン開始時だけカウントダウンする。
#[test]
fn crown_buffs_entering_followers_and_counts_down_on_own_turns() {
    let db = card_db();
    let mut game = common::init_game(&db);
    put_in_hand(&mut game, Seat::First, &[CROWN], 4);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).board[0].countdown, Some(4));
    put_in_hand(&mut game, Seat::First, &[QUICKBLADER], 1);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let quick = &game.player(Seat::First).board[1];
    assert_eq!((quick.atk, quick.life), (2, 2));

    for left in [3, 2, 1] {
        game.step(&db, Action::EndTurn).unwrap(); // 相手のターン：変わらない。
        assert_eq!(game.player(Seat::First).board[0].countdown, Some(left + 1));
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(game.player(Seat::First).board[0].countdown, Some(left));
    }
    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    let me = game.player(Seat::First);
    assert!(
        me.board.iter().all(|u| u.card != CardId::new(CROWN)),
        "destroyed at 0"
    );
    assert_eq!(me.tally.destroyed_amulets, vec![CardId::new(CROWN)]);
    assert_eq!(me.cemetery, 1);
}

// 《文面:10922110》
//
// スペルをプレイしたときにカウントダウンする(card:90021210) と、旗を出すカード。

// 1. 旗が場にあるときスペルをプレイすると、旗のカウントが1減る。
#[test]
fn flag_counts_down_when_spell_played() {
    let db = card_db();
    let mut game = common::init_game(&db);
    // (card:10922110) はカウント7の旗を場に出し、(card:90021320)（スペル）を手札に加える。
    put_in_hand(&mut game, Seat::First, &[GUNNER], 10);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(flag_countdowns(&game), vec![7]);
    assert_eq!(
        game.player(Seat::First).hand[0].card(),
        CardId::new(GOLDEN_CUP)
    );

    // (card:90021320) をプレイすると旗のスペルプレイ時の能力が働き、カウントが6になる。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(flag_countdowns(&game), vec![6]);
}

#[test]
fn scout_summons_flag_and_evolve_adds_golden_shoes() {
    let db = card_db();
    let mut game = common::init_game(&db);
    put_in_hand(&mut game, Seat::First, &[SCOUT], 10);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(flag_countdowns(&game), vec![7]);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.turns_taken = 5;
    p1.ep = 2;
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).hand.len(), 1);
    assert_eq!(
        game.player(Seat::First).hand[0].card(),
        CardId::new(GOLDEN_SHOES)
    );
}

// 2. (card:10923310) が出した旗はそのプレイではカウントダウンしない。【エンハンス】では旗を2枚出し、4ダメージ。
#[test]
fn age_d_or_keeps_its_new_flag_at_seven_and_enhances() {
    let db = card_db();
    // 基本（4 PP）：旗1枚のカウントは7（6ではない）、相手のフォロワーに2ダメージ。
    let mut game = common::init_game(&db);
    set_enemy_lives(&db, &mut game, &[2, 5]);
    put_in_hand(&mut game, Seat::First, &[AGE_D_OR], 10);
    common::player_mut(&mut game, Seat::First).pp = 4;
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(flag_countdowns(&game), vec![7], "new flag is not triggered");
    let opp = &game.player(Seat::Second).board;
    assert_eq!(opp.len(), 1);
    assert_eq!(opp[0].life, 3);

    // 既存の旗がある状態で【エンハンス】（6 PP）：既存の旗は6に減り、新しい旗2枚は7のまま。
    // 相手のフォロワーに4ダメージ。
    let mut game = common::init_game(&db);
    set_enemy_lives(&db, &mut game, &[4, 6]);
    put_in_hand(&mut game, Seat::First, &[SCOUT, AGE_D_OR], 10);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(flag_countdowns(&game), vec![7]);

    common::player_mut(&mut game, Seat::First).pp = 6;
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(flag_countdowns(&game), vec![6, 7, 7]);
    let opp = &game.player(Seat::Second).board;
    assert_eq!(opp.len(), 1);
    assert_eq!(opp[0].life, 2);
}

// 3. (card:10924110) は先に旗を出し、場の旗すべてのカウントを5減らす。
#[test]
fn barbaros_summons_flag_then_subtracts_five_from_all_flags() {
    let db = card_db();
    let mut game = common::init_game(&db);
    put_in_hand(&mut game, Seat::First, &[SCOUT, BARBAROS], 10);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(flag_countdowns(&game), vec![7]);

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    // 既存の旗も新しく出した旗も7から2になる。
    assert_eq!(flag_countdowns(&game), vec![2, 2]);
}

// 4. カウントが0になった旗は破壊され、相手のリーダーへ2点。
#[test]
fn flag_reaching_zero_destroys_and_deals_two_to_enemy_leader() {
    let db = card_db();
    let mut game = common::init_game(&db);
    put_in_hand(
        &mut game,
        Seat::First,
        &[SCOUT, GOLDEN_CUP, GOLDEN_CUP, BARBAROS],
        10,
    );
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    // スペルを2回プレイ：既存の旗は7 → 6 → 5。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(flag_countdowns(&game), vec![5]);

    let opp_life = game.player(Seat::Second).life;
    common::player_mut(&mut game, Seat::First).pp = 10;
    // このカードがカウント7の2枚目の旗を出してから場の旗すべてを5減らす。1枚目はカウント0になって壊れ、2枚目はカウント2。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(flag_countdowns(&game), vec![2]);
    assert_eq!(game.player(Seat::Second).life, opp_life - 2);
}
