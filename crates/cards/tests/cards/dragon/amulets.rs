//! アミュレット。【カウントダウン】と【アクト】。

use super::*;
use crate::common;

// (card:10342210) の【アクト】は1ターンに1回。次の自分のターンにまた働く [rule:amulet.act]。
#[test]
fn scorn_engage_once_per_turn_paying_pp() {
    let db = card_db();
    let mut game = common::init_game(&db);
    enemy_follower(&mut game, 1, 3, Keywords::WARD);
    play(&db, &mut game, Seat::First, DISDAIN_NATION, 2);
    assert!(engages(&db, &game).is_empty(), "no PP left");
    common::player_mut(&mut game, Seat::First).pp = 2;
    game.step(&db, Action::Engage { unit: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).pp, 1);
    assert_eq!(game.player(Seat::Second).board[0].life, 2);
    assert!(engages(&db, &game).is_empty(), "once per turn");
    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(engages(&db, &game), vec![0]);
}

// (card:10143210) の【アクト】は(card:90043110) を出し、選んだ手札を捨てる。
#[test]
fn fan_summons_and_discards() {
    let db = card_db();
    let mut game = common::init_game(&db);
    play(&db, &mut game, Seat::First, FAN, 1);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 3;
    p1.hand = vec![common::make_hand_card(600, QUICKBLADER)];
    game.step(&db, Action::Engage { unit: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    let me = game.player(Seat::First);
    assert!(me.hand.is_empty());
    assert_eq!(me.board[1].card, CardId::new(90043110));
    assert_eq!(me.pp, 0);
}

// 手札が空でも【アクト】は使える。捨てる段は飛ばす [rule:amulet.act-choose-empty] 《カードQ&A:10143210》。
#[test]
fn fan_engages_with_an_empty_hand() {
    let db = card_db();
    let mut game = common::init_game(&db);
    play(&db, &mut game, Seat::First, FAN, 1);
    common::player_mut(&mut game, Seat::First).pp = 3;
    assert!(game.player(Seat::First).hand.is_empty());
    assert_eq!(engages(&db, &game), vec![0]);
    game.step(&db, Action::Engage { unit: 0 }).unwrap();
    let me = game.player(Seat::First);
    assert_eq!(me.board[1].card, CardId::new(90043110));
    assert_eq!(me.pp, 0);
}

// (card:11144120) は残り2PPでは本体を出せず、【結晶】のアミュレットとして場に出る。
#[test]
fn filene_whitefrost_is_played_as_its_crystal_when_short_of_pp() {
    let db = card_db();
    let mut g = setup(&db, &[], 2);
    play(&db, &mut g, Seat::First, FILENE_WHITEFROST, 2);
    assert_eq!(board_ids(&g, Seat::First), vec![FILENE_CRYSTAL]);
    assert_eq!(g.player(Seat::First).pp, 0);
}

// (card:11144122) の【アクト】は自身を破壊して、選んだ相手のフォロワーに3ダメージ。
#[test]
fn filene_crystal_destroys_itself_and_deals_3() {
    let db = card_db();
    let mut g = setup(&db, &[], 2);
    enemy_follower(&mut g, 1, 5, Keywords::NONE);
    play(&db, &mut g, Seat::First, FILENE_WHITEFROST, 2);
    g.step(&db, Action::Engage { unit: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert!(g.player(Seat::First).board.is_empty());
    assert_eq!(g.player(Seat::Second).board[0].life, 2);
}

// 相手のフォロワーがいなくても【アクト】は使え、自身を破壊するだけ [rule:amulet.act-choose-empty]。
#[test]
fn filene_crystal_engages_without_a_target() {
    let db = card_db();
    let mut g = setup(&db, &[], 2);
    play(&db, &mut g, Seat::First, FILENE_WHITEFROST, 2);
    assert_eq!(engages(&db, &g), vec![0]);
    g.step(&db, Action::Engage { unit: 0 }).unwrap();
    assert!(g.player(Seat::First).board.is_empty());
}
