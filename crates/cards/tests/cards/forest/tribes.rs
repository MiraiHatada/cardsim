//! 妖精のタイプを条件にする能力。

use super::*;
use crate::common;
use crate::common::card_db;

// 《文面:10011210》
#[test]
fn riot_garden_damages_when_a_fairy_enters() {
    let db = card_db();
    let mut game = setup_game(&db);
    add_unit(
        &mut game,
        Seat::Second,
        201,
        QUICKBLADER,
        CardKind::Follower,
        2,
        5,
        Keywords::NONE,
        Evolution::None,
    );

    give_hand(&mut game, Seat::First, RIOT_GARDEN);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    // 手札に(card:90011110) 1枚。
    assert_eq!(game.player(Seat::First).hand.len(), 1);
    assert_eq!(game.player(Seat::First).hand[0].card(), CardId::new(FAIRY));
    assert_eq!(game.player(Seat::First).board[0].countdown, Some(2));

    // 妖精でないフォロワーをプレイしてもダメージは入らない。
    give_hand(&mut game, Seat::First, QUICKBLADER);
    game.step(&db, Action::Play { hand: 1 }).unwrap();
    assert_eq!(game.player(Seat::Second).board[0].life, 5);

    // 妖精フォロワー（手札の(card:90011110)）をプレイすると1ダメージ。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::Second).board[0].life, 4);
}

// 《文面:10511120》
#[test]
fn forest_hanetsuki_master_damages_when_a_fairy_enters() {
    let db = card_db();
    let mut game = setup_game(&db);
    give_hand(&mut game, Seat::First, FOREST_HANETSUKI_MASTER);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    // (card:10511120) と(card:90011110)。
    assert_eq!(game.player(Seat::First).board.len(), 2);
    assert_eq!(game.player(Seat::First).board[1].card, CardId::new(FAIRY));
    // (card:90011110) が出たので相手のリーダーの体力が1減る。
    assert_eq!(game.player(Seat::Second).life, 19);

    // 妖精でないフォロワーをプレイしてもダメージは入らない。
    give_hand(&mut game, Seat::First, QUICKBLADER);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::Second).life, 19);

    // (card:10511120) を進化させると【ファンファーレ】の能力がもう一度働き、さらに1ダメージ。
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).board.len(), 4);
    assert_eq!(game.player(Seat::Second).life, 18);
}

// 《文面:10513110》
#[test]
fn guiding_boatman_gives_bane_to_fairies_on_super_evolve() {
    let db = card_db();
    let mut game = setup_game(&db);
    add_unit(
        &mut game,
        Seat::First,
        101,
        QUICKBLADER,
        CardKind::Follower,
        1,
        1,
        Keywords::NONE,
        Evolution::None,
    );
    give_hand(&mut game, Seat::First, GUIDING_BOATMAN);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    // 盤面は(card:10021110) と(card:10513110) に(card:90011110) 3枚を加えた5体になる。
    assert_eq!(game.player(Seat::First).board.len(), 5);

    // 添え字1の(card:10513110) を超進化させる。
    game.step(&db, Action::SuperEvolve { unit: 1 }).unwrap();
    let board = &game.player(Seat::First).board;
    // (card:10021110) は妖精ではないので【必殺】を持たない。
    assert!(!board[0].keywords.contains(Keywords::BANE));
    // (card:10513110) も妖精ではないので【必殺】を持たない。
    assert!(!board[1].keywords.contains(Keywords::BANE));
    // (card:90011110) 3体は【必殺】を持つ。
    assert!(board[2].keywords.contains(Keywords::BANE));
    assert!(board[3].keywords.contains(Keywords::BANE));
    assert!(board[4].keywords.contains(Keywords::BANE));
}

/// 《文面:10311120》
///
/// (card:90011110) が場に出ると+1/+0。
#[test]
fn fairy_sword_bearer_grows_when_a_fairy_enters() {
    let db = card_db();
    let mut g = setup_hand(&db, &[FAIRY], 1);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, FAIRY_SWORD_BEARER, 1, 3)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board[0].atk, 2, "this gets +1/+0");
    assert_eq!(me.board[0].life, 3, "its life does not rise");
}
