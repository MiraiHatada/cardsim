//! 行動の番号（強化学習の行動の空間）。

use crate::common::*;
use cardsim_core::state::OPENING_HAND;
use cardsim_core::{ACTION_SPACE, Action, Game, Pick, Rng, Seat};

#[test]
fn index_round_trips_over_the_whole_space() {
    for i in 0..ACTION_SPACE {
        let a = Action::from_index(i).expect("every index decodes");
        assert_eq!(a.index(), i, "{a:?}");
    }
    assert_eq!(Action::Choose(Pick::EnemyLeader).index(), 95);
    assert_eq!(
        Action::from_index(95),
        Some(Action::Choose(Pick::EnemyLeader))
    );
    for i in 90..95 {
        assert!(matches!(Action::from_index(i), Some(Action::Engage { .. })));
    }
    assert_eq!(Action::Engage { unit: 4 }.index(), 94);
    assert_eq!(Action::from_index(ACTION_SPACE), None);
}

/// マリガンの交換は `swap` のビットで選ぶので、行動の番号は手札の枚数 `n` に対して `1 << n` 通り。
/// 手札が4枚より多いと、番号が `Play` の範囲と重なる。
/// `action.rs` のコンパイル時の assert が `OPENING_HAND` と行動の空間の先頭の16通りを合わせてある。
#[test]
fn a_mulligan_offers_one_action_per_set_of_swaps() {
    let db = db();
    let game = Game::new(&db, [deck(1, 40), deck(2, 40)], 9).unwrap();
    assert_eq!(game.player(Seat::First).hand.len(), OPENING_HAND);
    let mulligan = game.legal_actions(&db);
    assert_eq!(mulligan.len(), 1 << OPENING_HAND);
    // 番号は `Mulligan` の範囲に収まる。
    assert!(mulligan.iter().all(|a| a.index() < 16), "{mulligan:?}");
    // 手札より多いビットを使う交換は無い。
    assert!(
        mulligan
            .iter()
            .all(|a| matches!(a, Action::Mulligan { swap } if *swap < (1 << OPENING_HAND) as u8)),
        "{mulligan:?}"
    );
}

// 実際のゲームの合法手は `0..ACTION_SPACE` の中で重複しない番号を持つので、`ACTION_SPACE` の長さのマスクは `Game::legal_actions` が返す集合をちょうど表す。
#[test]
fn legal_actions_have_distinct_indices_in_random_games() {
    let db = db();
    for seed in 0..50 {
        let mut deck_b = deck(3, 20);
        deck_b.extend(deck(4, 20));
        let mut game = Game::new(&db, [deck(2, 40), deck_b], seed).unwrap();
        let mut rng = Rng::new(seed);
        for _ in 0..2000 {
            if game.is_over() {
                break;
            }
            let actions = game.legal_actions(&db);
            let mut seen = [false; ACTION_SPACE];
            for a in &actions {
                let i = a.index();
                assert!(i < ACTION_SPACE);
                assert!(!seen[i], "duplicate index {i}");
                seen[i] = true;
                assert_eq!(Action::from_index(i), Some(*a));
            }
            game.step(&db, actions[rng.below(actions.len())]).unwrap();
        }
    }
}

/// 引き直すカードは戻す前に山札から引くので、山札の枚数までしか引き直せない。
#[test]
fn a_redraw_never_takes_more_cards_than_the_deck_has() {
    let db = db();
    for (size, choices) in [(4, 1), (5, 5), (6, 11), (7, 15), (8, 16)] {
        let game = Game::new(&db, [deck(1, size), deck(1, 40)], 1).expect("a game");
        let legal = game.legal_actions(&db);
        assert_eq!(legal.len(), choices, "a deck of {size}");
        for swap in 0..=u8::MAX {
            let action = Action::Mulligan { swap };
            assert_eq!(
                game.is_legal(&db, action),
                legal.contains(&action),
                "{swap}"
            );
        }
        for action in legal {
            game.clone().step(&db, action).expect("a legal redraw");
        }
    }
}

/// 手札が `OPENING_HAND` より多いマリガンでは、`legal_actions` の `debug_assert` が止める。
/// 手札を直接書いて `OPENING_HAND` 枚より多くする。
///
/// `debug_assert` は release のビルドに無いので、このテストも debug のビルドだけに置く。
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "more than OPENING_HAND")]
fn a_mulligan_with_more_cards_than_the_opening_hand_panics() {
    let db = db();
    let mut game = Game::new(&db, [deck(1, 40), deck(2, 40)], 10).unwrap();
    let extra = game.player(Seat::First).deck[0].clone();
    game.players[Seat::First.index()].hand.push(extra);
    assert!(game.player(Seat::First).hand.len() > OPENING_HAND);
    let _ = game.legal_actions(&db);
}
