//! 【奥義】のゲージと、ゲージが10以上のときの働き。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use crate::common::card_db;
use cardsim_core::{Action, CardId, CardKind, Evolution, Keywords, Pick, Seat};

#[test]
fn gran_djeeta_modes_and_evolution_at_full_gauge() {
    let db = card_db();

    // ゲージ9でモード(1): 相手のフォロワーに5ダメージ。進化しない。
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.turns_taken = 6;
    p1.pp = 10;
    p1.max_pp = 10;
    let mut gd = common::make_hand_card(100, GRAN_DJEETA);
    gd.state_mut().evolutions_seen = 3;
    p1.hand = vec![gd];
    common::player_mut(&mut game, Seat::Second).board = vec![common::make_unit(
        200,
        QUICKBLADER,
        CardKind::Follower,
        1,
        5,
        Keywords::NONE,
        1,
    )];
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
    assert!(game.player(Seat::Second).board.is_empty());
    assert_eq!(game.player(Seat::First).board[0].evolution, Evolution::None);

    // ゲージ10でモード(2): スペルを飛ばしてフォロワーを2枚引き、進化する。
    let mut game = common::init_game(&db);
    let deck = vec![
        common::deck_card(&mut game, FIRE_BREATH),
        common::deck_card(&mut game, QUICKBLADER),
        common::deck_card(&mut game, FIRE_BREATH),
        common::deck_card(&mut game, RIPE_FISH),
        common::deck_card(&mut game, FIRE_BREATH),
    ];
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.turns_taken = 6;
    p1.pp = 10;
    p1.max_pp = 10;
    p1.deck = deck.into();
    let mut gd = common::make_hand_card(100, GRAN_DJEETA);
    gd.state_mut().evolutions_seen = 4;
    p1.hand = vec![gd];
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Mode(1))).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board[0].evolution, Evolution::Evolved);
    assert_eq!(p1.board[0].atk, 5);
    assert_eq!(p1.board[0].life, 4);
    assert_eq!(p1.hand.len(), 2);
    assert_eq!(p1.hand[0].card(), CardId::new(RIPE_FISH));
    assert_eq!(p1.hand[1].card(), CardId::new(QUICKBLADER));
    // 《文面:10403110》
    // 【モード】の文の直後の【奥義】は、選んだモードより後に働く [rule:mode.at-trigger-sentence]。
    // モードで引いたフォロワーは、その後の進化を目撃する。
    assert_eq!(p1.hand[0].state().evolutions_seen, 1);
    assert_eq!(p1.hand[1].state().evolutions_seen, 1);
}
