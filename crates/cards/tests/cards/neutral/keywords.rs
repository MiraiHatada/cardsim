//! キーワードが与える働き。キーワードはスクリプトが書き込む。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use cardsim_core::{Action, CardId, Evolution, Keywords, Pick, Seat, Target};

#[test]
fn catalina_takes_three_from_a_big_hit() {
    let db = common::card_db();
    let mut g = common::init_game(&db);
    common::player_mut(&mut g, Seat::First).board =
        vec![unit(600, QUICKBLADER, 6, 9, Keywords::NONE)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(
        700,
        CATALINA,
        5,
        5,
        db.get(CardId::new(CATALINA)).marks(),
    )];
    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Follower(0),
        },
    )
    .unwrap();
    assert_eq!(g.player(Seat::Second).board[0].life, 2);
}

/// 《文面:10302110》
/// 手札で【必殺】を得て、プレイした後も持つ [rule:in-hand.enemy-super-evolve]。
#[test]
fn grieving_stander_gains_bane_when_an_enemy_super_evolves() {
    let db = common::card_db();
    let mut g = setup(&db, &[10302110], 2);
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 1, Keywords::NONE)];
    g.step(&db, Action::EndTurn).unwrap();
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    assert!(
        g.player(Seat::First).hand[0]
            .state()
            .keywords
            .contains(Keywords::BANE),
        "has bane in hand"
    );
    g.step(&db, Action::EndTurn).unwrap();
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert!(
        me.board[0].keywords.contains(Keywords::BANE),
        "keeps bane after play"
    );
    assert!(me.board[0].keywords.contains(Keywords::WARD), "ward");
}

/// 相手が効果で超進化しても、手札の(card:10302110) は【必殺】を得る [rule:in-hand.enemy-super-evolve]。
#[test]
fn grieving_stander_gains_bane_when_an_enemy_super_evolves_by_effect() {
    const GOLDEN_KNIGHT: u32 = 10423110;
    let db = common::card_db();
    let mut g = setup(&db, &[10302110], 2);
    g.step(&db, Action::EndTurn).unwrap();
    {
        let opp = common::player_mut(&mut g, Seat::Second);
        opp.hand = vec![common::make_hand_card(800, GOLDEN_KNIGHT)];
        opp.max_pp = 6;
        opp.pp = 6;
    }
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
    assert_eq!(
        g.player(Seat::Second).board[0].evolution,
        Evolution::SuperEvolved,
        "effect super evolution"
    );
    assert!(
        g.player(Seat::First).hand[0]
            .state()
            .keywords
            .contains(Keywords::BANE),
        "the hand card sees the enemy's effect super evolution"
    );
}

/// 《文面:10303110》
/// 手札で【疾走】を得て、プレイした後も持つ。
#[test]
fn courageous_fulfilled_gains_storm_when_an_enemy_super_evolves() {
    let db = common::card_db();
    let mut g = setup(&db, &[10303110], 3);
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 1, Keywords::NONE)];
    g.step(&db, Action::EndTurn).unwrap();
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    assert!(
        g.player(Seat::First).hand[0]
            .state()
            .keywords
            .contains(Keywords::STORM),
        "has storm in hand"
    );
    g.step(&db, Action::EndTurn).unwrap();
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert!(
        me.board[0].keywords.contains(Keywords::STORM),
        "keeps storm after play"
    );
    assert!(me.board[0].keywords.contains(Keywords::RUSH), "rush");
}

/// (card:90004110) は【アポカリプスデッキ】の中身。疾走はスクリプトが書き込む。
#[test]
fn silent_warlord_has_storm() {
    let db = common::card_db();
    let def = db.get(CardId::new(90004110));
    assert!(def.keywords.contains(Keywords::STORM), "storm");
    assert_eq!((def.atk, def.life), (10, 10));
}

/// 《文面:10603110》
#[test]
fn wandering_beast_gets_three_different_keywords() {
    let db = common::card_db();
    let all = [
        Keywords::STORM,
        Keywords::BANE,
        Keywords::INTIMIDATE,
        Keywords::DRAIN,
        Keywords::AURA,
        Keywords::BARRIER,
    ];
    for seed in 0..30 {
        let mut game = common::build_game(
            &db,
            [common::deck(10021110, 40), common::deck(10021110, 40)],
            seed,
        );
        let p = common::player_mut(&mut game, Seat::First);
        p.hand.clear();
        p.board.clear();
        play(&db, &mut game, 10603110, 10);
        let keywords = game.player(Seat::First).board[0].keywords;
        assert_eq!(all.iter().filter(|&&k| keywords.contains(k)).count(), 3);
    }
}

/// 選んだキーワードは場のカードの表示で両者に見える [rule:visible.random-option]。
#[test]
fn wandering_beast_reveals_the_chosen_keywords_to_the_opponent() {
    let db = common::card_db();
    let mut game = setup(&db, &[10603110], 10);
    let start = game.trace().expect("the test game is sealed").len();
    play(&db, &mut game, 10603110, 10);
    common::assert_options_revealed_to_both(&game, start);
}
