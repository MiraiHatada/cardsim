//! リーダーが持つクレスト。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use crate::common::card_db;
use cardsim_core::{Action, CardKind, Evolution, Keywords, Seat};

/// 《文面:10204122》
#[test]
fn grimnir_crest_needs_a_super_evolved_follower() {
    let db = card_db();
    let mut game = common::init_game(&db);
    hold_crest(
        &mut game,
        Seat::First,
        800 + GRIMNIR_CREST % 100,
        GRIMNIR_CREST,
        None,
    );
    common::player_mut(&mut game, Seat::Second).board = vec![common::make_unit(
        900,
        QUICKBLADER,
        CardKind::Follower,
        1,
        5,
        Keywords::NONE,
        0,
    )];
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(game.player(Seat::Second).board[0].life, 5);
    game.step(&db, Action::EndTurn).unwrap();
    let mut u = board_card(&db, 601, QUICKBLADER);
    u.evolution = Evolution::SuperEvolved;
    common::player_mut(&mut game, Seat::First).board = vec![u];
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(game.player(Seat::Second).board[0].life, 3);
}

/// 《文面:11103312》
///
/// 1ターンに1回で、次の自分のターンにまた働く [rule:crest.once-per-own-turn]。相手のフォロワーの攻撃では働かない。
#[test]
fn snack_crest_heals_once_on_each_own_turn() {
    let db = card_db();
    let mut g = setup(&db, &[], 10);
    hold_crest(&mut g, Seat::First, 800, 11103312, Some(4));
    common::player_mut(&mut g, Seat::First).life = 10;
    common::player_mut(&mut g, Seat::First).board = vec![
        unit(700, QUICKBLADER, 1, 9, Keywords::NONE),
        unit(701, QUICKBLADER, 1, 9, Keywords::NONE),
    ];
    let attack = |g: &mut cardsim_core::Game, attacker| {
        g.step(
            &db,
            Action::Attack {
                attacker,
                target: cardsim_core::Target::Leader,
            },
        )
        .unwrap();
    };
    attack(&mut g, 0);
    assert_eq!(g.player(Seat::First).life, 11);
    attack(&mut g, 1);
    assert_eq!(g.player(Seat::First).life, 11);

    g.step(&db, Action::EndTurn).unwrap();
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(900, QUICKBLADER, 1, 9, Keywords::STORM)];
    attack(&mut g, 0);
    assert_eq!(
        g.player(Seat::First).life,
        10,
        "an enemy attack does not heal"
    );

    g.step(&db, Action::EndTurn).unwrap();
    attack(&mut g, 0);
    assert_eq!(g.player(Seat::First).life, 11);
}

/// 《文面:11104110》
#[test]
fn alice_grants_her_crest_from_twelve_neutral_cards() {
    let db = card_db();
    for (in_deck, crests) in [(10, 0), (11, 1)] {
        let mut g = setup(&db, &[10001110, QUICKBLADER], 10);
        let mut deck = vec![10001110; in_deck];
        deck.push(QUICKBLADER);
        common::set_deck(&mut g, Seat::First, &deck);
        common::player_mut(&mut g, Seat::First).board = vec![board_card(&db, 700, 11104110)];
        g.step(&db, Action::Evolve { unit: 0 }).unwrap();
        let held = &g.player(Seat::First).leader_area.crests;
        assert_eq!(held.len(), crests, "{in_deck} neutral cards in the deck");
        assert!(held.iter().all(|c| c.card.raw() == 11104112));
    }
}

/// 《文面:11104112》
#[test]
fn alice_crest_buffs_the_board_when_a_neutral_follower_evolves() {
    let db = card_db();
    // ニュートラルと他のクラスのフォロワーを進化させて比べる。
    for (evolved, stats, ep) in [(0, [(5, 5), (2, 2)], 2), (1, [(2, 2), (3, 3)], 1)] {
        let mut g = setup(&db, &[], 10);
        hold_crest(&mut g, Seat::First, 800, 11104112, None);
        common::player_mut(&mut g, Seat::First).board = vec![
            board_card(&db, 700, 10001110),
            board_card(&db, 701, QUICKBLADER),
        ];
        g.step(&db, Action::Evolve { unit: evolved }).unwrap();
        let me = g.player(Seat::First);
        let seen: Vec<_> = me.board.iter().map(|u| (u.atk, u.life)).collect();
        assert_eq!(seen, stats);
        assert_eq!(me.ep, ep);
    }
}

/// (card:11104112) は同じターンの2回目の進化では働かない [rule:crest.once-per-own-turn]。
/// 2回目の進化は(card:10203120) の【エンハンス_5】で起こす。
#[test]
fn alice_crest_works_once_in_a_turn() {
    let db = card_db();
    let mut g = setup(&db, &[10203120], 10);
    hold_crest(&mut g, Seat::First, 800, 11104112, None);
    common::player_mut(&mut g, Seat::First).board = vec![board_card(&db, 700, 10001110)];
    let stats = |g: &cardsim_core::Game| -> Vec<(i32, i32)> {
        let board = &g.player(Seat::First).board;
        board.iter().map(|u| (u.atk, u.life)).collect()
    };
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(stats(&g), [(5, 5)], "2/2, +2/+2 and +1/+1");
    assert_eq!(g.player(Seat::First).ep, 2, "one spent and one back");

    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(stats(&g), [(5, 5), (4, 4)], "only the evolution adds");
    assert_eq!(g.player(Seat::First).ep, 2);
}

// 実機：(card:11104112) を持って(card:11103110) を進化させる。
// 【進化時】のダメージで相手のフォロワーが破壊された後に、クレストが自分の場の2体を+1/+1してEPを1回復する [rule:evolve.ally-evolved-crest]。
#[test]
fn feena_evolve_damage_lands_before_alice_crest_buffs_the_board() {
    const FEENA: u32 = 11103110; // (card:11103110)
    const ALICE_CREST: u32 = 11104112; // (card:11104112)
    let db = card_db();
    let mut g = setup(&db, &[], 10);
    hold_crest(&mut g, Seat::First, 800, ALICE_CREST, None);
    common::player_mut(&mut g, Seat::First).board = vec![
        board_card(&db, 700, UNYIELDING_FIGHTER),
        board_card(&db, 701, FEENA),
    ];
    enemy_followers(&db, &mut g, &[3]);
    let ep = g.player(Seat::First).ep;
    let mut moments = g
        .step_recording(&db, Action::Evolve { unit: 1 })
        .expect("feena evolves");
    moments.extend(
        g.step_recording(&db, Action::Choose(Pick::Enemy(0)))
            .expect("the target is chosen"),
    );
    assert_eq!(
        common::event_trace(&moments),
        vec![
            format!("evolved {FEENA} super=false"),
            format!("damaged {QUICKBLADER} 3"),
            format!("destroyed Second {QUICKBLADER}"),
            format!("fired First {ALICE_CREST}"),
            format!("stats changed {UNYIELDING_FIGHTER}"),
            format!("stats changed {FEENA}"),
        ],
        "the evolve damage destroys the follower, then the crest works"
    );
    assert_eq!(g.player(Seat::First).ep, ep, "one spent and one back");
}
