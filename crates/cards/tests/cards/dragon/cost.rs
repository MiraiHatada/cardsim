//! 手札とデッキのコストの変更。

use super::*;
use crate::common;

// (card:10441120) は自分の場のフォロワーが超進化するとき、元のコストが3ならコスト0になる。
#[test]
fn marippe_is_free_this_turn_after_cost3_super_evolves() {
    let db = card_db();
    for (card, expect) in [(QUICKBLADER, 2), (ENGINEER, 0)] {
        let mut game = common::init_game(&db);
        ready_to_super_evolve(&mut game, card);
        set_hand(&mut game, Seat::First, &[MARIPPE]);
        game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
        assert_eq!(costs(&db, &game, Seat::First), vec![(MARIPPE, expect)]);
    }
    // ターンが終わると2に戻る。
    let mut game = common::init_game(&db);
    ready_to_super_evolve(&mut game, ENGINEER);
    set_hand(&mut game, Seat::First, &[MARIPPE]);
    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(costs(&db, &game, Seat::First)[0], (MARIPPE, 2));
}

// (card:10441120) は元のコストが3のフォロワーが超進化するとコスト0になり、残りPPが0でもプレイできる。
#[test]
fn marippe_checks_original_cost_and_plays_for_free() {
    let db = card_db();
    let mut game = common::init_game(&db);
    ready_to_super_evolve(&mut game, ENGINEER);
    common::player_mut(&mut game, Seat::First).board[0].atk = 9;
    set_hand(&mut game, Seat::First, &[MARIPPE]);
    common::player_mut(&mut game, Seat::First).pp = 0;
    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    assert!(game.legal_actions(&db).contains(&Action::Play { hand: 0 }));
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).board.len(), 2);
}

// 永続の変更が一時的な0に重なると、ターンが終わっても残る。0になったあとに-2が重なると生のコストは-2（表示0）、ターン後は2 - 2 = 0。
#[test]
fn marippe_temporary_cost_then_strike() {
    let db = card_db();
    let mut game = common::init_game(&db);
    ready_to_super_evolve(&mut game, ENGINEER);
    set_hand(&mut game, Seat::First, &[STRIKE, MARIPPE]);
    common::player_mut(&mut game, Seat::First).pp = 6;
    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    let h = &game.player(Seat::First).hand[0];
    assert_eq!(h.raw_cost(db.get(h.card)), -2);
    game.step(&db, Action::EndTurn).unwrap();
    let h = &game.player(Seat::First).hand[0];
    assert_eq!(h.raw_cost(db.get(h.card)), 0);
}

// (card:10244120) はデッキのコストを半分にする。切り上げで、2回なら7 → 4 → 2。
#[test]
fn hochan_halves_deck_costs() {
    let db = card_db();
    for (before, expect) in [(0, 4), (1, 2)] {
        let mut game = common::init_game(&db);
        // デッキの各カードはそのカードに働いた半減の回数を持つ。
        let mut cards = vec![
            common::deck_card(&mut game, QUICKBLADER),
            common::deck_card(&mut game, GRANT),
            common::deck_card(&mut game, BLADE),
        ];
        for h in &mut cards {
            h.state.deck_halvings = before;
        }
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.deck = cards.into();
        p1.deck_cost_halvings = before;
        p1.pp = 8;
        p1.max_pp = 8;
        set_hand(&mut game, Seat::First, &[HOCHAN]);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.player(Seat::First).deck_cost_halvings, before + 1);
        game.step(&db, Action::EndTurn).unwrap();
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(costs(&db, &game, Seat::First), vec![(BLADE, expect)]);
        let h = &game.player(Seat::First).hand[0];
        assert_eq!(db.get(h.card).cost, 7, "original cost unchanged");
    }
}

#[test]
fn dragonic_strike_lowers_a_hand_card() {
    let db = card_db();
    let mut game = common::init_game(&db);
    set_hand_and_pp(&mut game, Seat::First, &[STRIKE], 6);
    assert!(
        !game.legal_actions(&db).contains(&Action::Play { hand: 0 }),
        "needs another hand card"
    );
    set_hand_and_pp(&mut game, Seat::First, &[STRIKE, BLADE], 6);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    assert_eq!(costs(&db, &game, Seat::First), vec![(BLADE, 5)]);
}

// (card:10641310) はコスト4で捨てるとコスト2で戻る。コスト2では戻らない。
#[test]
fn tentou_grant_returns_once() {
    let db = card_db();
    let mut game = common::init_game(&db);
    set_hand_and_pp(&mut game, Seat::First, &[GRANT], 3);
    discard_with_dragonewt(&db, &mut game, 0);
    assert_eq!(costs(&db, &game, Seat::First), vec![(GRANT, 2)]);
    discard_with_dragonewt(&db, &mut game, 0);
    assert!(costs(&db, &game, Seat::First).is_empty());
}

// (card:10643310) は7 → 5 → 3と下がり、コスト3で捨てると戻らない。コスト5でプレイすると5ダメージ。
#[test]
fn beheading_blade_steps_down() {
    let db = card_db();
    let mut game = common::init_game(&db);
    set_hand_and_pp(&mut game, Seat::First, &[BLADE], 3);
    discard_with_dragonewt(&db, &mut game, 0);
    assert_eq!(costs(&db, &game, Seat::First), vec![(BLADE, 5)]);

    let mut played = game.clone();
    common::player_mut(&mut played, Seat::Second).board = vec![common::make_unit(
        900,
        QUICKBLADER,
        CardKind::Follower,
        1,
        6,
        Keywords::NONE,
        0,
    )];
    common::player_mut(&mut played, Seat::First).pp = 5;
    played.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(played.player(Seat::Second).board[0].life, 1, "X = 5");

    discard_with_dragonewt(&db, &mut game, 0);
    assert_eq!(costs(&db, &game, Seat::First), vec![(BLADE, 3)]);
    discard_with_dragonewt(&db, &mut game, 0);
    assert!(costs(&db, &game, Seat::First).is_empty());
}

// (card:10504110) は【ファンファーレ】で手札をすべて捨て、（2）でデッキから2枚引き、引いた2枚のコストを-8。
#[test]
fn getenou_discards_and_draws_cheap() {
    let db = card_db();
    let mut game = common::init_game(&db);
    common::set_deck(&mut game, Seat::First, &[QUICKBLADER, BLADE, GRANT]);
    set_hand_and_pp(
        &mut game,
        Seat::First,
        &[GETENOU, QUICKBLADER, QUICKBLADER],
        8,
    );
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let moments = game
        .step_recording(&db, Action::Choose(Pick::Mode(1)))
        .expect("choose the mode");
    assert_eq!(
        moments
            .iter()
            .filter(|moment| matches!(
                moment.event,
                cardsim_core::ViewEvent::Discarded { seat: Seat::First, card }
                    if card.truth == CardId::new(QUICKBLADER)
            ))
            .count(),
        2,
        "the two Quickbladers in the hand are discarded"
    );
    let mut got = costs(&db, &game, Seat::First);
    got.sort_unstable();
    assert_eq!(got, vec![(GRANT, 0), (BLADE, 0)]);
    assert_eq!(
        game.player(Seat::First).cards_sent_to_cemetery,
        2,
        "the two discarded Quickbladers"
    );
}

// 《文面:10241110》
// 通常の進化では下がらず、超進化では下がる [rule:in-hand.super-evolve]。
#[test]
fn in_hand_cost_drops_on_super_evolution() {
    let db = card_db();
    for (action, expect) in [
        (
            Action::Evolve { unit: 0 },
            vec![(10241110, 10), (ENGINEER, 3)],
        ),
        (
            Action::SuperEvolve { unit: 0 },
            vec![(10241110, 7), (ENGINEER, 1)],
        ),
    ] {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.turns_taken = 8;
        p1.board = vec![common::make_unit(
            1,
            QUICKBLADER,
            CardKind::Follower,
            1,
            1,
            Keywords::NONE,
            0,
        )];
        set_hand_and_pp(&mut game, Seat::First, &[10241110, ENGINEER], 0);
        game.step(&db, action).unwrap();
        assert_eq!(costs(&db, &game, Seat::First), expect, "{action:?}");
    }
}

/// (card:10104110) の【超進化時】で(card:10002110) が超進化すると、コスト10の(card:10241110) は4になる《カードQ&A:10241110》。
#[test]
fn protected_wise_dragon_costs_four_after_two_super_evolutions() {
    let db = card_db();
    let mut game = setup(&db, &[10241110], 0);
    {
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.board = vec![unit(&db, 600, 10104110), unit(&db, 601, 10002110)];
        p1.turns_taken = 7;
        p1.sep = 1;
    }
    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Ally(1))).unwrap();
    assert_eq!(
        game.player(Seat::First).board[1].evolution,
        Evolution::SuperEvolved,
        "Olivier super evolves Anriette"
    );
    assert_eq!(costs(&db, &game, Seat::First), vec![(10241110, 4)]);
}

// 生のコストは0未満まで下がる。2 - 3 = -1で表示は0、+1しても0 [rule:cost.negative]。
#[test]
fn negative_raw_cost_is_kept() {
    let db = card_db();
    let mut game = common::init_game(&db);
    set_hand_and_pp(&mut game, Seat::First, &[STRIKE, STRIKE, ENGINEER], 12);
    // (card:10243310) 2回を(card:10721110) に。3 → 1 → -1。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Hand(1))).unwrap();
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    let h = &game.player(Seat::First).hand[0];
    assert_eq!(h.cost(db.get(h.card)), 0);
    assert_eq!(h.state.cost_mod, -4, "raw cost -1");
}
