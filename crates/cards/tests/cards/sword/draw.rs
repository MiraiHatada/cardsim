//! デッキから引く・手札に加える効果。

use super::*;
use crate::common;
use crate::common::card_db;

// 《文面:10523310》
#[test]
fn eiyou_adds_two_or_four_coins() {
    let db = card_db();
    for (pp, n) in [(3, 2), (5, 4)] {
        let mut game = common::init_game(&db);
        put_in_hand(&mut game, Seat::First, &[REIKINKA], pp);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(hand_ids(&game, Seat::First), vec![GOLD_COIN; n], "pp {pp}");
    }
}

// (card:10722120)：【ファンファーレ】で2枚引き、(card:90021110) 2体を出す。【進化時】で相手のフォロワーに3ダメージ。
#[test]
fn medic_draws_two_summons_two_knights_and_evolve_damages() {
    let db = card_db();
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 5;
    p1.max_pp = 5;
    p1.turns_taken = 5;
    p1.ep = 1;
    p1.hand = vec![common::make_hand_card(1, MEDIC)];

    common::player_mut(&mut game, Seat::Second).board = vec![common::make_unit(
        2,
        DRAGON_FOLLOWER,
        CardKind::Follower,
        3,
        3,
        Keywords::NONE,
        1,
    )];

    // プレイ：2枚引き、(card:90021110) 2体を出す。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let p1 = game.player(Seat::First);
    assert_eq!(p1.hand.len(), 2);
    assert_eq!(p1.board.len(), 3);
    assert_eq!(p1.board[1].card, CardId::new(KNIGHT));
    assert_eq!(p1.board[2].card, CardId::new(KNIGHT));

    // 進化：相手のフォロワーに3ダメージ。
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    assert_eq!(game.player(Seat::Second).board.len(), 0);
}

// (card:10222120)：【ファンファーレ】でスペルを引き、【進化時】でPPを2回復。
#[test]
fn rakil_draws_a_spell_and_evolve_recovers_pp() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 4;
    p1.max_pp = 5;
    p1.turns_taken = 5;
    p1.ep = 1;
    p1.hand = vec![common::make_hand_card(1, RAKIL)];

    // デッキにフォロワーとスペルを入れ、条件に合うスペルを1枚だけ置く。
    common::set_deck(&mut game, Seat::First, &[QUICKBLADER, SHIELD_BASH]);

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.hand.len(), 1);
    assert_eq!(p1.hand[0].card(), CardId::new(SHIELD_BASH));
    assert_eq!(p1.pp, 0); // 4消費。

    // 進化：PPを2回復。
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.pp, 2);
    assert_eq!(p1.board[0].atk, 5); // 3 + 2 = 5。
    assert_eq!(p1.board[0].life, 5); // 3 + 2 = 5。
}

// 《文面:10124120》
//
// ロイヤル・フォロワーだけを引き、ニュートラルには【バリア】を付けない。
#[test]
fn silver_knight_commander_emilia_draws_only_sword_followers() {
    let db = card_db();
    let mut g = evolvable_game(&db, &[EMILIA], 10);
    let mut deck: Vec<cardsim_core::ReserveCard> = Vec::new();
    for _ in 0..10 {
        deck.extend(common::deck_cards(&mut g, NEUTRAL_FOLLOWER, 1)); // ニュートラル・フォロワー
        deck.extend(common::deck_cards(&mut g, QUICKBLADER, 1)); // ロイヤル・フォロワー
    }
    common::player_mut(&mut g, Seat::First).deck = deck.into();
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.pp, 7, "10 − 6 ＋ 3");
    assert_eq!(me.hand.len(), 2);
    for h in &me.hand {
        assert_eq!(
            db.get(h.card()).class,
            cardsim_core::Class::Sword,
            "sword followers only"
        );
    }

    // 【超進化時】：自身以外のロイヤル・フォロワーに【バリア】を付ける（ニュートラルは含まない）。
    let mut g = evolvable_game(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![
        card_unit(&db, 600, EMILIA),
        follower_with_tribes(601, KNIGHT, 1, 1, cardsim_core::Tribes::OFFICER),
        follower(602, NEUTRAL_FOLLOWER, 2, 2),
    ];
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert!(
        me.board[1].keywords.contains(Keywords::BARRIER),
        "sword followers get Barrier"
    );
    assert!(
        !me.board[2].keywords.contains(Keywords::BARRIER),
        "neutral followers do not"
    );
}

// 《文面:10221310》
//
// 相手の手札が1枚増える。
#[test]
fn closed_deal_draws_two_and_the_opponent_draws_one() {
    let db = card_db();
    let mut g = evolvable_game(&db, &[CLOSED_DEAL], 2);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).hand.len(), 2);
    assert_eq!(
        g.player(Seat::Second).hand.len(),
        1,
        "the opponent draws one from their deck"
    );
}

// 《文面:10223120》
//
// (card:90023110) を手札に加え、【超進化時】に他のフォロワーを+1/+1する。
#[test]
fn holiday_princess_prim_adds_nonya_and_buffs_on_super_evolve() {
    let db = card_db();
    let mut g = evolvable_game(&db, &[PRIM], 2);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(hand_ids(&g, Seat::First), vec![NONYA], "Nonya is added");
    assert!(me.board[0].keywords.contains(Keywords::AMBUSH), "Stealth");

    let mut g = evolvable_game(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![
        card_unit(&db, 600, PRIM),
        follower_with_tribes(601, KNIGHT, 1, 1, cardsim_core::Tribes::OFFICER),
    ];
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!((me.board[1].atk, me.board[1].life), (2, 2), "+1/+1");
}

/// 《文面:10022120》
#[test]
fn rusty_draws_every_copy_with_storm_on_super_evolve() {
    use cardsim_core::Keywords;
    let db = card_db();
    let rusty = 10022120;
    let mut game = evolvable_game(&db, &[], 10);
    common::set_deck(
        &mut game,
        Seat::First,
        &[rusty, common::QUICKBLADER, rusty, common::QUICKBLADER],
    );
    let p = common::player_mut(&mut game, Seat::First);
    p.board = vec![card_unit(&db, 700, rusty)];
    p.sep = 1;
    p.turns_taken = 10;
    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    let hand = &game.player(Seat::First).hand;
    assert_eq!(hand.len(), 2);
    for card in hand {
        assert_eq!(card.card().raw(), rusty);
        assert!(card.state().keywords.contains(Keywords::STORM));
    }
}

// 《文面:11121110》
#[test]
fn donation_thief_takes_treasures_and_pays_the_opponent_a_coin() {
    let db = card_db();
    let mut game = evolvable_game(&db, &[11121110], 2);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        hand_ids(&game, Seat::First),
        [GOLDEN_SHOES, GOLDEN_NECKLACE]
    );
    assert_eq!(hand_ids(&game, Seat::Second), [GOLD_COIN]);
}

// 《文面:11121310》
#[test]
fn appraisal_of_arms_adds_a_golden_sword_only_when_enhanced() {
    let db = card_db();
    for (pp, expected) in [(1, vec![QUICKBLADER]), (2, vec![QUICKBLADER, GOLDEN_SWORD])] {
        let mut game = evolvable_game(&db, &[11121310], pp);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(hand_ids(&game, Seat::First), expected, "pp {pp}");
    }
}

// 《文面:11123110》
#[test]
fn tina_recovers_and_adds_snowmen_to_the_hand_by_the_enhance_paid() {
    let db = card_db();
    // `(開始時のPP, 回復後のPP, 手札)`
    for (pp, left, hand) in [
        (3, 0, vec![]),
        (4, 1, vec![90001130]),
        (7, 4, vec![90001130, 90001140]),
    ] {
        let mut game = evolvable_game(&db, &[11123110], pp);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let me = game.player(Seat::First);
        assert!(me.board[0].keywords.contains(Keywords::RUSH));
        assert_eq!(me.pp, left, "pp {pp}");
        assert_eq!(hand_ids(&game, Seat::First), hand, "pp {pp}");
    }
}
