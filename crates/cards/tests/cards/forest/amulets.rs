//! アミュレット：【カウントダウン】と【アクト】。

use super::*;
use crate::common;
use crate::common::card_db;

// 《文面:10911210》
#[test]
fn forest_trap_destroys_itself_and_the_entering_follower() {
    let db = card_db();
    let mut game = setup_game(&db);
    give_hand(&mut game, Seat::First, FOREST_TRAP);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).board.len(), 1);
    assert_eq!(
        game.player(Seat::First).board[0].card,
        CardId::new(FOREST_TRAP)
    );

    // 自分のターンを終了して相手のターンにする。
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(game.phase, Phase::Main(Seat::Second));

    // 相手がフォロワーをプレイする。
    give_hand(&mut game, Seat::Second, QUICKBLADER);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    // (card:10911210) と出たフォロワーの両方が破壊される。
    assert!(game.player(Seat::First).board.is_empty());
    assert!(game.player(Seat::Second).board.is_empty());
}

/// 《文面:10112210》
///
/// 【ファンファーレ】の2枚と、【アクト】の破壊と強化。
#[test]
fn phosphorescent_rock_fanfare_and_engage() {
    let db = card_db();
    let mut g = setup_hand(&db, &[PHOSPHORESCENT_ROCK], 4);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, QUICKBLADER, 1, 1)];
    common::player_mut(&mut g, Seat::First).combo = 2;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        hand_ids(&g, Seat::First),
        vec![FAIRY, FOREST_MYSTERY],
        "forest mystery also at combo 3"
    );

    g.step(&db, Action::Engage { unit: 1 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1, "the engage destroys this");
    assert_eq!(
        (me.board[0].atk, me.board[0].life),
        (2, 2),
        "one own follower gets +1/+1"
    );
}

/// 《文面:10113210》
///
/// ターン終了時のドローと【アクト】。
#[test]
fn holy_tree_staff_turn_end_draw_and_engage() {
    let db = card_db();
    let mut g = setup_hand(&db, &[HOLY_TREE_STAFF], 3);
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 10]);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    common::player_mut(&mut g, Seat::First).combo = 5;
    g.step(&db, Action::EndTurn).unwrap();
    assert_eq!(
        hand_ids(&g, Seat::First),
        vec![QUICKBLADER],
        "one card at turn end with combo 3"
    );

    let mut g = setup_hand(&db, &[HOLY_TREE_STAFF], 3);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, QUICKBLADER, 1, 1)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Engage { unit: 1 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    let me = g.player(Seat::First);
    assert!(
        me.board.is_empty(),
        "destroyed and returned another card to the hand"
    );
    assert_eq!(hand_ids(&g, Seat::First), vec![QUICKBLADER]);
}
