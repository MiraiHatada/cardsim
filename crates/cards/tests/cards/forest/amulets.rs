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

// (card:10911210) は最初に出たフォロワーと一緒に破壊され、後から出たフォロワーは残る《カードQ&A:10911210》。
#[test]
fn forest_trap_destroys_only_the_first_of_three_entering_soldiers() {
    let db = card_db();
    let mut game = setup_game(&db);
    give_hand(&mut game, Seat::First, FOREST_TRAP);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::EndTurn).unwrap();

    common::player_mut(&mut game, Seat::Second).hand.clear();
    give_hand(&mut game, Seat::Second, 10621310); // (card:10621310)
    // 罠の無い同じ盤面で出る3体の個体を見て、どれが残るかを比べる。
    let mut without_trap = game.clone();
    common::player_mut(&mut without_trap, Seat::First)
        .board
        .clear();
    without_trap.step(&db, Action::Play { hand: 0 }).unwrap();
    let soldiers: Vec<_> = without_trap
        .player(Seat::Second)
        .board
        .iter()
        .map(|u| u.id)
        .collect();
    assert_eq!(soldiers.len(), 3);

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = game.player(Seat::First);
    assert!(me.board.is_empty(), "the trap is destroyed");
    let opp = game.player(Seat::Second);
    assert!(opp.board.iter().all(|u| u.card == CardId::new(10621110)));
    let left: Vec<_> = opp.board.iter().map(|u| u.id).collect();
    assert_eq!(left, soldiers[1..], "only the first soldier is destroyed");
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

// 自分の場にフォロワーがいなくても【アクト】は働き、自身は破壊される《カードQ&A:10112210》。
#[test]
fn phosphorescent_rock_engages_without_an_own_follower() {
    let db = card_db();
    let mut g = setup_hand(&db, &[PHOSPHORESCENT_ROCK], 2);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].card, CardId::new(PHOSPHORESCENT_ROCK));
    assert_eq!(hand_ids(&g, Seat::First), vec![FAIRY]);
    g.step(&db, Action::Engage { unit: 0 }).unwrap();
    assert!(
        g.player(Seat::First).board.is_empty(),
        "destroyed itself without choosing a follower"
    );
}

// 自分の場に他のカードがなくても【アクト】でき、自身は破壊される《カードQ&A:10113210》。
#[test]
fn holy_tree_staff_engages_without_an_own_follower() {
    let db = card_db();
    let mut g = setup_hand(&db, &[HOLY_TREE_STAFF], 3);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].card, CardId::new(HOLY_TREE_STAFF));
    g.step(&db, Action::Engage { unit: 0 }).unwrap();
    assert!(
        g.player(Seat::First).board.is_empty(),
        "destroyed itself without returning another card"
    );
}
