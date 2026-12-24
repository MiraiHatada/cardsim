//! 手札に加える・手札から場に出す・手札をコピーする効果。

use super::*;
use crate::common;
use crate::common::card_db;

// 《文面:10011110》
#[test]
fn fairy_tamer_adds_two_fairies() {
    let db = card_db();
    let mut game = setup_game(&db);
    give_hand(&mut game, Seat::First, FAIRY_TAMER);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let hand = &game.player(Seat::First).hand;
    assert_eq!(hand.len(), 2);
    assert_eq!(hand[0].card(), CardId::new(FAIRY));
    assert_eq!(hand[1].card(), CardId::new(FAIRY));
}

// 《文面:10612110》
#[test]
fn merciful_carrier_adds_a_verdant_fairy() {
    let db = card_db();
    let mut game = setup_game(&db);
    give_hand(&mut game, Seat::First, MERCIFUL_CARRIER);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    assert_eq!(game.player(Seat::First).hand.len(), 1);
    assert_eq!(
        game.player(Seat::First).hand[0].card(),
        CardId::new(VERDANT_FAIRY)
    );
}

/// 《文面:10111310》
///
/// 手札に2枚。
#[test]
fn fairy_gathering_adds_two() {
    let db = card_db();
    let mut g = setup_hand(&db, &[FAIRY_GATHERING], 1);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(hand_ids(&g, Seat::First), vec![FAIRY, FAIRY]);
}

/// 《文面:10112130》
///
/// 他のカードを手札に戻し、超進化でPPが3回復する。
#[test]
fn baby_carbuncle_returns_a_card_and_recovers_pp() {
    let db = card_db();
    let mut g = setup_hand(&db, &[BABY_CARBUNCLE], 5);
    common::player_mut(&mut g, Seat::First).max_pp = 10;
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, QUICKBLADER, 1, 1)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1, "only this remains after the return");
    assert_eq!(me.board[0].card, CardId::new(BABY_CARBUNCLE));
    assert_eq!(hand_ids(&g, Seat::First), vec![QUICKBLADER]);
    assert_eq!(me.pp, 3, "after paying cost 2");

    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).pp, 6, "PP is recovered by 3");
}

// PP最大値9でエクストラPPを有効にし、3コストのカードをプレイする。残り7PPで超進化すると3PP回復する《カードQ&A:10112130》。
// 回復は通常のPPの最大値で止まり、エクストラPPの枠は回復しない [rule:zones.pp-recover-cap]。
#[test]
fn baby_carbuncle_recovers_three_pp_with_extra_pp_armed() {
    let db = card_db();
    let gospel = 10102310; // (card:10102310)
    let mut g = setup_hand(&db, &[gospel], 9);
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.max_pp = 9;
        me.pp = 9;
        me.extra_pp = true;
        me.extra_pp_armed = true;
        me.board = vec![unit(600, BABY_CARBUNCLE, 2, 2)];
    }
    assert_eq!(g.player(Seat::First).available_pp(), 10);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.available_pp(), 7, "10 - the cost 3");
    assert_eq!(me.pp, 6, "the normal PP is spent first");
    assert!(me.extra_pp && me.extra_pp_armed, "the extra PP stays");

    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.pp, 9, "recovered 3 up to the max PP");
    assert_eq!(me.available_pp(), 10, "visible PP recovers by 3");

    // 最大9・残り7から3回復する盤面でも、通常のPPは最大値で止まり、エクストラPPの枠は回復しない。
    let mut g = setup_hand(&db, &[BABY_CARBUNCLE], 9);
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.max_pp = 9;
        me.pp = 9;
        me.extra_pp = true;
        me.extra_pp_armed = true;
        me.board = vec![unit(600, QUICKBLADER, 1, 1)];
    }
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    assert_eq!(g.player(Seat::First).pp, 7, "9 - the cost 2");
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(
        me.pp, 9,
        "the recovery stops at the max PP, not at max plus the extra PP slot"
    );
    assert_eq!(
        me.available_pp(),
        10,
        "the extra PP slot is not recovered into"
    );
}

// 《文面:10012120》
#[test]
fn selwyn_returns_an_enemy_follower_on_super_evolve() {
    let db = card_db();
    let mut game = setup_game(&db);

    add_follower(&mut game, Seat::First, 101, SELWYN, 4, 6);
    add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 1, 1);

    // 相手のフォロワー1枚を選んで手札に戻す。
    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    let opp = game.player(Seat::Second);
    assert!(opp.board.is_empty());
    assert_eq!(opp.hand.len(), 1);
    assert_eq!(opp.hand[0].card(), CardId::new(QUICKBLADER));
}

// 《文面:10012310》
#[test]
fn insect_notice_returns_a_card_and_damages() {
    let db = card_db();
    let mut game = setup_game(&db);

    // 自分の場にフォロワーとアミュレットを置く。
    add_follower(&mut game, Seat::First, 101, QUICKBLADER, 1, 1);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.board.push(common::make_unit_with_tribes(
        102,
        FAIRY,
        CardKind::Amulet,
        0,
        0,
        Keywords::NONE,
        0,
        cardsim_core::Tribes::PIXIE,
    ));

    add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 1, 3);

    give_hand(&mut game, Seat::First, INSECT_NOTICE);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    let legal = game.legal_actions(&db);
    // アミュレットも選べる。
    assert!(legal.contains(&Action::Choose(Pick::Ally(0))));
    assert!(legal.contains(&Action::Choose(Pick::Ally(1))));

    // アミュレット（添え字1）を選ぶ。
    game.step(&db, Action::Choose(Pick::Ally(1))).unwrap();

    let me = game.player(Seat::First);
    // アミュレットが戻り、フォロワー（101）だけが場に残る。
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].id.0, test_id(101).0);
    assert_eq!(me.hand.len(), 1);
    assert_eq!(me.hand[0].card(), CardId::new(FAIRY));

    // 相手のフォロワーに2ダメージ（3から1）。
    let opp = game.player(Seat::Second);
    assert_eq!(opp.board[0].life, 1);
}

#[test]
fn spa_resort_monkey_copies_an_enemy_hand_card() {
    let db = card_db();

    let mut game = setup_game(&db);
    let opp = common::player_mut(&mut game, Seat::Second);
    opp.hand = vec![common::make_hand_card(301, GENTLE_TRENT)];

    give_hand(&mut game, Seat::First, SPA_RESORT_MONKEY);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let opp = game.player(Seat::Second);
    assert_eq!(opp.hand.len(), 1);
    assert_eq!(opp.hand[0].card(), CardId::new(GENTLE_TRENT));

    let me = game.player(Seat::First);
    assert_eq!(me.hand.len(), 1);
    assert_eq!(me.hand[0].card(), CardId::new(GENTLE_TRENT));

    // 進化
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();

    let opp = game.player(Seat::Second);
    assert_eq!(opp.hand.len(), 1);

    let me = game.player(Seat::First);
    assert_eq!(me.hand.len(), 2);
    assert_eq!(me.hand[0].card(), CardId::new(GENTLE_TRENT));
    assert_eq!(me.hand[1].card(), CardId::new(GENTLE_TRENT));
}

#[test]
fn lholesforce_replaces_the_hand_with_enemy_deck_copies() {
    let db = card_db();

    let mut game = setup_game(&db);
    let opp_deck = vec![
        common::deck_card(&mut game, GENTLE_TRENT),
        common::deck_card(&mut game, STRAY_BEASTMAN),
        common::deck_card(&mut game, GOBLIN),
        common::deck_card(&mut game, ALFHEIM),
        common::deck_card(&mut game, QUICKBLADER),
        common::deck_card(&mut game, TIA),
    ];
    let me = common::player_mut(&mut game, Seat::First);
    me.combo = 2;
    me.hand = vec![
        common::make_hand_card(101, FAIRY),
        common::make_hand_card(102, FAIRY),
    ];
    let opp = common::player_mut(&mut game, Seat::Second);
    opp.deck = opp_deck.into();
    let opp_deck_len = opp.deck.len();

    give_hand(&mut game, Seat::First, LHOLESFORCE);
    game.step(&db, Action::Play { hand: 2 }).unwrap();

    let me = game.player(Seat::First);
    // プレイで `combo` は3になり、+3/+3されて4/4になる。
    assert_eq!(me.combo, 3);
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].card, CardId::new(LHOLESFORCE));
    assert_eq!((me.board[0].atk, me.board[0].life), (4, 4));

    // 進化
    let moments = game
        .step_recording(&db, Action::Evolve { unit: 0 })
        .expect("evolve");
    assert_eq!(
        moments
            .iter()
            .filter(|moment| matches!(
                moment.event,
                cardsim_core::ViewEvent::Discarded { seat: Seat::First, card }
                    if card.truth == CardId::new(FAIRY)
            ))
            .count(),
        2,
        "both Fairies in the hand are discarded"
    );

    let opp = game.player(Seat::Second);
    assert_eq!(opp.deck.len(), opp_deck_len);

    let me = game.player(Seat::First);
    assert_eq!(me.cemetery, 2);

    assert_eq!(me.hand.len(), 6);
    for h in &me.hand {
        assert!(opp.deck.iter().any(|d| d.card() == h.card()));
        // 通常の進化ではコストを下げない（【超進化時】の段だけが下げる）。
        assert_eq!(
            h.cost(db.get(h.card())),
            db.get(h.card()).cost,
            "a normal evolve does not discount the copies"
        );
    }
}

#[test]
fn salvational_bravery_copies_an_enemy_hand_card_with_a_discount() {
    let db = card_db();

    let mut game = setup_game(&db);
    let deck = vec![common::deck_card(&mut game, STRAY_BEASTMAN)];
    let opp = common::player_mut(&mut game, Seat::Second);
    opp.hand = vec![common::make_hand_card(301, GENTLE_TRENT)];

    let me = common::player_mut(&mut game, Seat::First);
    me.deck = deck.into();

    give_hand(&mut game, Seat::First, SALVATIONAL_BRAVERY);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let me = game.player(Seat::First);
    assert_eq!(me.hand.len(), 2);

    let copy = &me.hand[0];
    assert_eq!(copy.card(), CardId::new(GENTLE_TRENT));
    assert_eq!(copy.cost(db.get(copy.card())), 3);
    assert_eq!(copy.state().cost.permanent(), -1);

    let drawn = &me.hand[1];
    assert_eq!(drawn.card(), CardId::new(STRAY_BEASTMAN));
    assert_eq!(drawn.cost(db.get(drawn.card())), 2);
    assert_eq!(drawn.state().cost.permanent(), 0);
}

// 《文面:11012120》
#[test]
fn garden_elf_adds_forest_mystery_and_a_fairy_at_turn_end() {
    let db = card_db();
    let mut game = setup_game(&db);
    give_hand(&mut game, Seat::First, GARDEN_ELF);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(game.player(Seat::First).hand.is_empty());

    game.step(&db, Action::EndTurn).unwrap();
    let hand = &game.player(Seat::First).hand;
    assert_eq!(hand.len(), 2);
    assert_eq!(hand[0].card(), CardId::new(FOREST_MYSTERY));
    assert_eq!(hand[1].card(), CardId::new(FAIRY));
}

// 《文面:11013310》
#[test]
fn noshe_interrogation_damages_and_gives_the_rat_storm_with_two_original_cost_one_cards() {
    let db = card_db();

    // 元のコスト1のカードが無ければ【疾走】は付かない。
    {
        let mut game = setup_game(&db);
        add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 5, 6);
        give_hand(&mut game, Seat::First, NOSHE_INTERROGATION);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        assert_eq!(game.player(Seat::Second).board[0].life, 1, "5 damage");
        let hand = &game.player(Seat::First).hand;
        assert_eq!(hand.len(), 1);
        assert_eq!(hand[0].card(), CardId::new(CURIOUS_RAT));
        assert!(!hand[0].state().keywords.contains(Keywords::STORM));
    }

    // 元のコスト1のカードが2枚あれば【疾走】が付く。
    {
        let mut game = setup_game(&db);
        add_follower_with_tribes(
            &mut game,
            Seat::First,
            101,
            FAIRY,
            1,
            1,
            cardsim_core::Tribes::PIXIE,
        );
        add_follower_with_tribes(
            &mut game,
            Seat::First,
            102,
            FAIRY,
            1,
            1,
            cardsim_core::Tribes::PIXIE,
        );
        add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 5, 6);
        give_hand(&mut game, Seat::First, NOSHE_INTERROGATION);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        assert_eq!(game.player(Seat::Second).board[0].life, 1, "5 damage");
        let hand = &game.player(Seat::First).hand;
        assert_eq!(hand.len(), 1);
        assert!(hand[0].state().keywords.contains(Keywords::STORM));
    }
}

// 《文面:11113310》
#[test]
fn sacred_tree_hues_returns_a_card_and_draws_at_combo_three() {
    let db = card_db();
    for (played_before, hand_len) in [(1, 1), (2, 2)] {
        let mut g = setup_hand(&db, &[11113310], 1);
        common::player_mut(&mut g, Seat::First).combo = played_before;
        add_follower(&mut g, Seat::First, 701, QUICKBLADER, 1, 1);
        step(&mut g, &db, Action::Play { hand: 0 });
        choose(&mut g, &db, cardsim_core::Pick::Ally(0));
        assert!(g.player(Seat::First).board.is_empty());
        let hand = hand_ids(&g, Seat::First);
        assert_eq!(hand.len(), hand_len, "combo {played_before}+1");
        assert_eq!(hand[0], QUICKBLADER);
    }
}
