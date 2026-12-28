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
    common::player_mut(&mut game, Seat::First).board[0].atk_parts = cardsim_core::Timed::settled(9);
    common::player_mut(&mut game, Seat::First).board[0].refresh_atk();
    set_hand(&mut game, Seat::First, &[MARIPPE]);
    common::player_mut(&mut game, Seat::First).pp = 0;
    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    assert!(game.legal_actions(&db).contains(&Action::Play { hand: 0 }));
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).board.len(), 2);
}

// 超進化した元のコスト3のフォロワーが能力の解決前に場を離れても、(card:10441120) のコストは0になる [rule:resolve.subject-filter-at-event]。
#[test]
fn marippe_checks_original_cost_at_the_super_evolution_event() {
    let db = common::db_with_self_leaving_evolver();
    let mut game = common::init_game(&db);
    ready_to_super_evolve(&mut game, common::SELF_LEAVING_EVOLVER);
    set_hand(&mut game, Seat::First, &[MARIPPE]);
    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    assert!(
        game.player(Seat::First).board.is_empty(),
        "the follower left the field before the hand ability resolved"
    );
    assert_eq!(
        costs(&db, &game, Seat::First)
            .into_iter()
            .find(|&(card, _)| card == MARIPPE),
        Some((MARIPPE, 0)),
        "the hand ability checks the follower's original cost at the event"
    );
}

// 元のコスト4のフォロワーは、コストを下げて出してから超進化させても(card:10441120) のコストを下げない。
#[test]
fn marippe_ignores_a_discounted_original_cost_four_follower() {
    let db = card_db();
    let mut game = common::init_game(&db);
    let p = common::player_mut(&mut game, Seat::First);
    p.turns_taken = 8;
    p.pp = 4;
    p.max_pp = 4;
    let mut discounted = common::make_hand_card(600, GOLIATH);
    discounted.state_mut().cost = cardsim_core::Timed::settled(-1);
    p.hand = vec![common::make_hand_card(601, MARIPPE), discounted];
    game.step(&db, Action::Play { hand: 1 }).unwrap();
    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    assert_eq!(
        costs(&db, &game, Seat::First)
            .into_iter()
            .find(|&(card, _)| card == MARIPPE),
        Some((MARIPPE, 2))
    );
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
    assert_eq!(h.raw_cost(db.get(h.card())), -2);
    game.step(&db, Action::EndTurn).unwrap();
    let h = &game.player(Seat::First).hand[0];
    assert_eq!(h.raw_cost(db.get(h.card())), 0);
}

// (card:90044310) の（2）で上がったコストを(card:10441120) の能力で0にする。
// 指定はそれまでの+1も消す [rule:stats.set-overrides]。+1も指定と同じターンの終わりで切れるので、最後の確認は+1が消えたかを見分けない。
#[test]
fn a_timed_cost_set_clears_the_opponent_turn_cost_rise() {
    let db = card_db();
    let mut game = common::init_game(&db);
    ready_to_super_evolve(&mut game, ENGINEER);
    set_hand(&mut game, Seat::First, &[MARIPPE]);
    set_hand(&mut game, Seat::Second, &[FROST_BREATH]);
    {
        let p = common::player_mut(&mut game, Seat::Second);
        p.pp = 3;
        p.max_pp = 3;
    }
    let cost = |game: &Game| {
        let card = game
            .player(Seat::First)
            .hand
            .iter()
            .find(|h| h.card() == CardId::new(MARIPPE))
            .expect("Marippe is in the hand");
        card.cost(db.get(card.card()))
    };
    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Mode(1))).unwrap();
    assert_eq!(cost(&game), 3, "+1 until the opponent turn ends");
    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    assert_eq!(
        cost(&game),
        0,
        "the timed set clears the opponent-turn cost rise"
    );
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(
        cost(&game),
        2,
        "back to the printed cost after the set expires"
    );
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
            h.state_mut().deck_halvings = before;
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
        assert_eq!(db.get(h.card()).cost, 7, "original cost unchanged");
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
    assert_eq!(h.cost(db.get(h.card())), 0);
    assert_eq!(h.state().cost.permanent(), -4, "raw cost -1");
}

// (card:11143310) は選んだ手札のコストを-2する。0より下がらない。
#[test]
fn gifts_of_fellowship_lowers_the_chosen_card_by_2() {
    let db = card_db();
    for (card, cost) in [(WINGED_DRAGON.raw(), 3), (QUICKBLADER, 0)] {
        let mut g = setup(&db, &[GIFTS, card], 3);
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
        assert_eq!(costs(&db, &g, Seat::First), vec![(card, cost)]);
    }
}

// (card:11144110) はデッキのコスト6以上をすべて5にする。コスト7のまま出したので、相手のフォロワーは無傷。
#[test]
fn fennie_sets_the_expensive_deck_cards_to_5() {
    let db = card_db();
    let mut g = setup(&db, &[], 7);
    common::set_deck(
        &mut g,
        Seat::First,
        &[FROST_DRAGON, CRAFTSMAN, WINGED_DRAGON.raw(), ZELL_MISTRAL],
    );
    enemy_follower(&mut g, 1, 10, Keywords::NONE);
    play(&db, &mut g, Seat::First, FENNIE, 7);
    let mut deck: Vec<(u32, u8)> = g
        .player(Seat::First)
        .deck
        .iter()
        .map(|h| (h.card().raw(), h.cost(db.get(h.card()))))
        .collect();
    deck.sort_unstable();
    let mut expected = vec![
        (FROST_DRAGON, 5),
        (CRAFTSMAN, 5),
        (WINGED_DRAGON.raw(), 5),
        (ZELL_MISTRAL, 2),
    ];
    expected.sort_unstable();
    assert_eq!(deck, expected);
    assert_eq!(g.player(Seat::Second).board[0].life, 10);
}

// コストを5以下にしてから出すと、相手のフォロワーすべてに5ダメージ [rule:cost.own-cost-at-play]。
#[test]
fn fennie_played_at_cost_5_damages_the_enemy_followers() {
    let db = card_db();
    let mut g = setup(&db, &[GIFTS, FENNIE], 8);
    common::player_mut(&mut g, Seat::Second).board = vec![
        follower(900, QUICKBLADER, 1, 5),
        follower(901, QUICKBLADER, 1, 6),
    ];
    let enemy_life = g.player(Seat::Second).life;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    assert_eq!(costs(&db, &g, Seat::First), vec![(FENNIE, 5)]);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let enemy: Vec<i32> = g
        .player(Seat::Second)
        .board
        .iter()
        .map(|u| u.life)
        .collect();
    assert_eq!(enemy, vec![1]);
    assert_eq!(g.player(Seat::Second).life, enemy_life);
}

/// (card:10244120) はコストを半分にして端数を切り上げる。
/// 2枚目は変更後のコストをさらに半分にする 《カードQ&A:10244120#1》 《カードQ&A:10244120#2》。
/// 18は9に、9は5になる。
#[test]
fn two_fennies_halve_the_halved_cost_rounding_up() {
    let db = card_db();
    let dimension = 10134310;
    let mut game = setup(&db, &[HOCHAN, HOCHAN], 8);
    common::set_deck(&mut game, Seat::First, &[dimension]);
    common::set_deck(&mut game, Seat::Second, &[QUICKBLADER; 10]);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    common::player_mut(&mut game, Seat::First).pp = 8;
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(costs(&db, &game, Seat::First), vec![(dimension, 5)]);
}

/// 半分にしてコスト2になった(card:10001130) を(card:10243310) で選ぶと0になる 《カードQ&A:10243310》。
#[test]
fn dragonic_strike_lowers_a_halved_goliath_to_zero() {
    let db = card_db();
    let mut game = setup(&db, &[HOCHAN], 8);
    common::set_deck(&mut game, Seat::First, &[GOLIATH]);
    common::set_deck(&mut game, Seat::Second, &[QUICKBLADER; 10]);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(costs(&db, &game, Seat::First), vec![(GOLIATH, 2)]);
    let me = common::player_mut(&mut game, Seat::First);
    me.pp = 6;
    me.hand.push(common::make_hand_card(990, STRIKE));
    game.step(&db, Action::Play { hand: 1 }).unwrap();
    game.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    assert_eq!(costs(&db, &game, Seat::First), vec![(GOLIATH, 0)]);
}

/// (card:90044310) でコスト5になった(card:10001130) を(card:10101110) でデッキに戻す。
/// すぐに引き直すとコストは5のままで、ターン終了時に4に戻る 《カードQ&A:90044310#1》。
#[test]
fn a_redrawn_goliath_keeps_the_frost_cost_until_the_turn_ends() {
    let db = card_db();
    let mut game = frost_then_ruby(&db, 1, 42);
    assert_eq!(
        costs(&db, &game, Seat::First),
        vec![(QUICKBLADER, 1), (GOLIATH, 5)]
    );
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(
        costs(&db, &game, Seat::First),
        vec![(QUICKBLADER, 1), (GOLIATH, 4)]
    );
}

/// (card:10001130) をデッキに戻して次の自分のターンに引くと、コストは4に戻っている 《カードQ&A:90044310#2》。
#[test]
fn a_goliath_left_in_the_deck_is_back_to_four_the_next_turn() {
    let db = card_db();
    // (card:10001130) がデッキに残る seed を探す。
    let mut game = (0..40)
        .map(|seed| frost_then_ruby(&db, 2, seed))
        .find(|g| {
            g.player(Seat::First)
                .deck
                .iter()
                .any(|c| c.card() == CardId::new(GOLIATH))
        })
        .expect("some seed draws the other card");
    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    assert!(costs(&db, &game, Seat::First).contains(&(GOLIATH, 4)));
}

/// 相手が(card:90044310) を使った次の自分のターンに、手札の(card:10001130) を(card:10101110) で戻した盤面。
/// 自分のデッキは `deck` 枚の(card:10021110) で、そのうち1枚はターン開始時に引く。
fn frost_then_ruby(db: &CardDb, deck: usize, seed: u64) -> Game {
    let mut game = common::build_game(
        db,
        [common::deck(QUICKBLADER, 40), common::deck(QUICKBLADER, 40)],
        seed,
    );
    set_hand_and_pp(&mut game, Seat::First, &[10101110, GOLIATH], 10);
    common::set_deck(&mut game, Seat::First, &vec![QUICKBLADER; deck]);
    game.step(db, Action::EndTurn).unwrap();
    set_hand_and_pp(&mut game, Seat::Second, &[FROST_BREATH], 10);
    game.step(db, Action::Play { hand: 0 }).unwrap();
    game.step(db, Action::Choose(Pick::Mode(1))).unwrap();
    game.step(db, Action::EndTurn).unwrap();
    common::player_mut(&mut game, Seat::First).pp = 10;
    assert_eq!(
        costs(db, &game, Seat::First)[1],
        (GOLIATH, 5),
        "raised in the hand"
    );
    game.step(db, Action::Play { hand: 0 }).unwrap();
    let at = game
        .player(Seat::First)
        .hand
        .iter()
        .position(|h| h.card() == CardId::new(GOLIATH))
        .unwrap();
    game.step(db, Action::Choose(Pick::Hand(at))).unwrap();
    game
}
