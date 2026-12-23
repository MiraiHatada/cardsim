//! 与えられたテキスト（`Effect::GrantText`）。

use super::*;
use crate::common;
use crate::common::card_db;

/// 《文面:10272310》
///
/// 場に出して破壊すると1枚引く。
#[test]
fn icarus_grants_rush_and_last_words_to_a_hand_card() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[ICARUS, ANCIENT_ARTIFACT], 4));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    {
        let hand = &g.player(Seat::First).hand;
        assert_eq!(hand.len(), 1);
        assert!(hand[0].state().keywords.contains(Keywords::RUSH), "rush");
        assert_eq!(hand[0].granted().len(), 1, "grants one last words");
    }

    // 場に出して破壊すると、付与された【ラストワード】で1枚引く。
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let before = g.player(Seat::First).hand.len();
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, common::QUICKBLADER, 5, 5, 0)];
    attack_follower(&mut g, &db, 0, 0);
    assert!(g.player(Seat::First).board.is_empty(), "trade");
    assert_eq!(
        g.player(Seat::First).hand.len(),
        before + 1,
        "last words draws one"
    );
}

/// 《文面:10172320》
///
/// コピーは元のカードを手札に残したまま場に出て、付与されたテキストを持つ。
#[test]
fn rekido_puts_two_copies_with_the_text() {
    let db = card_db();
    // コピーが増えても手札とデッキは変わらない。
    let mut g = setup(
        &db,
        &Setup::evolvable(&[REKIDO, ANCIENT_ARTIFACT, ANCIENT_ARTIFACT], 5),
    );
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    choose_first(&mut g, &db);
    assert_eq!(
        board_ids(&g, Seat::First),
        vec![ANCIENT_ARTIFACT, ANCIENT_ARTIFACT]
    );
    for u in &g.player(Seat::First).board {
        assert_eq!(u.granted.len(), 1, "the copy has the text");
    }
    // 手札の元のカードは残る（コピーを出す）。
    assert_eq!(
        hand_ids(&g, Seat::First),
        vec![ANCIENT_ARTIFACT, ANCIENT_ARTIFACT]
    );
}

/// 候補が1枚以下ならプレイできない《カードQ&A:10172320》 [rule:discard.spell-needs-choice]。
#[test]
fn rekido_needs_two_candidates() {
    let db = card_db();
    let g = setup(&db, &Setup::evolvable(&[REKIDO, ANCIENT_ARTIFACT], 5));
    assert!(
        !g.legal_actions(&db).contains(&Action::Play { hand: 0 }),
        "not playable with one candidate"
    );
}

/// 《文面:10271210》
///
/// ファンファーレで2枚のコアが手札に来る。アクトで自身が破壊され、選んだカードのコピーが出る。
#[test]
fn catapult_adds_two_cores_and_its_engage_copies() {
    let db = card_db();
    let mut g = setup(&db, &Setup::evolvable(&[CATAPULT, ANCIENT_ARTIFACT], 4));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(board_ids(&g, Seat::First), vec![CATAPULT]);
    assert_eq!(
        hand_ids(&g, Seat::First),
        vec![ANCIENT_ARTIFACT, FUTURE_CORE, PAST_CORE],
        "two cores come to hand"
    );

    g.step(&db, Action::Engage { unit: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    assert_eq!(
        board_ids(&g, Seat::First),
        vec![ANCIENT_ARTIFACT],
        "the engage destroys itself and the copy enters"
    );
    assert_eq!(
        g.player(Seat::First).board[0].granted.len(),
        1,
        "the copy has the text"
    );
}

/// 《文面:10271210》
///
/// 付与元のアミュレットは、与えたテキストが名指す相手のターン終了時に破壊されない。
#[test]
fn catapult_is_not_destroyed_by_the_text_it_gives() {
    let db = card_db();
    let mut g = setup(&db, &Setup::evolvable(&[CATAPULT], 2));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::EndTurn).unwrap();
    assert_eq!(board_ids(&g, Seat::First), vec![CATAPULT], "own turn end");
    g.step(&db, Action::EndTurn).unwrap();
    assert_eq!(
        board_ids(&g, Seat::First),
        vec![CATAPULT],
        "opponent turn end"
    );
}

/// `cardsim_cards::PATCH_7_2` を戻したときの【ファンファーレ】は(card:90071210) 1枚だけ。
#[test]
fn catapult_old_version_adds_only_the_future_core() {
    let mut db = common::card_db();
    cardsim_cards::install_at(&mut db, &[cardsim_cards::PATCH_7_2]).expect("undo PATCH(7,2)");
    let mut g = setup(&db, &Setup::evolvable(&[CATAPULT], 2));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        hand_ids(&g, Seat::First),
        vec![FUTURE_CORE],
        "the old version adds only one core"
    );
}
