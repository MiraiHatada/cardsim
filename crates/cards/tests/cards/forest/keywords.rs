//! 印刷されたキーワードと、能力で与えるキーワード。

use super::*;
use crate::common;
use crate::common::card_db;

// 《文面:10712110》
#[test]
fn greenbreeze_rapier_gets_storm_at_combo_three() {
    let db = card_db();

    // 【コンボ_3】に届かなければ【疾走】を持たない。
    {
        let mut game = setup_game(&db);
        give_hand(&mut game, Seat::First, GREENBREEZE_RAPIER);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert!(
            !game.player(Seat::First).board[0]
                .keywords
                .contains(Keywords::STORM)
        );
    }

    // 【コンボ_3】を満たすと【疾走】を持つ。
    {
        let mut game = setup_game(&db);
        common::player_mut(&mut game, Seat::First).combo = 2;
        give_hand(&mut game, Seat::First, GREENBREEZE_RAPIER);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert!(
            game.player(Seat::First).board[0]
                .keywords
                .contains(Keywords::STORM)
        );
    }
}

// 《文面:90011110》
#[test]
fn fairy_has_rush() {
    let db = card_db();
    let mut game = setup_game(&db);
    give_hand(&mut game, Seat::First, FAIRY);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let board = &game.player(Seat::First).board;
    assert_eq!(board.len(), 1);
    assert!(board[0].keywords.contains(Keywords::RUSH));
}

/// 《文面:10211110》
///
/// 性質だけで能力は無い。
#[test]
fn wild_girl_is_rush_vanilla() {
    let db = card_db();
    let mut g = setup_hand(&db, &[WILD_GIRL], 3);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!((me.board[0].atk, me.board[0].life), (3, 3));
    assert!(me.board[0].keywords.contains(Keywords::RUSH), "rush");
    assert!(db.get(CardId::new(WILD_GIRL)).abilities.is_empty());
}

// 《文面:11112110》
#[test]
fn midwinter_leafman_shields_another_follower() {
    let db = card_db();
    let mut g = setup_hand(&db, &[11112110], 3);
    add_follower(&mut g, Seat::First, 701, QUICKBLADER, 1, 1);
    step(&mut g, &db, Action::Play { hand: 0 });
    assert!(
        !g.legal_actions(&db)
            .contains(&Action::Choose(Pick::Ally(1)))
    );
    choose(&mut g, &db, Pick::Ally(0));
    let board = &g.player(Seat::First).board;
    assert!(board[0].keywords.contains(cardsim_core::Keywords::BARRIER));
    assert!(!board[1].keywords.contains(cardsim_core::Keywords::BARRIER));
}
