//! タイプ（ゴーレム・マナリア・式神）を数える・選ぶ効果。

use super::*;
use crate::common;

// 《文面:10833110》
// マナリア・スペルはタイプがマナリアのスペル。マナリアでないスペルは安くならない。
#[test]
fn tico_evolve_cheapens_manaria_spells() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![TICO, WISDOM], 10));
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.turns_taken = 5;
        me.ep = 2;
    }
    let slot = hand_index(&g, TICO);
    step(&mut g, &db, Action::Play { hand: slot }); // ファンファーレで(card:90031310) 2枚
    step(&mut g, &db, Action::Evolve { unit: 0 });

    let me = g.player(Seat::First);
    let missiles: Vec<u8> = me
        .hand
        .iter()
        .filter(|h| h.card() == CardId::new(MANARIA_MISSILE))
        .map(|h| h.cost(db.get(h.card())))
        .collect();
    assert_eq!(missiles.len(), 2);
    assert!(missiles.iter().all(|&c| c == 0), "1 cost -1");
    let wisdom = me
        .hand
        .iter()
        .find(|h| h.card() == CardId::new(WISDOM))
        .expect("wisdom is in the hand");
    assert_eq!(
        wisdom.cost(db.get(wisdom.card())),
        1,
        "a non-Manaria spell is unchanged"
    );
}

// 《文面:10132120》
// Xは出した(card:90031110) も数える。
#[test]
fn wonderwitch_emil_counts_the_golem_it_summons() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![WONDERWITCH_EMIL], 5, 10));
    common::player_mut(&mut g, Seat::First).board = vec![
        unit_from_db(&db, 600, CLAY_GOLEM),
        unit_from_db(&db, 601, CLAY_GOLEM),
    ];
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(700, QUICKBLADER, 3, 3, Keywords::NONE, 0),
        unit(701, QUICKBLADER, 3, 3, Keywords::NONE, 0),
    ];
    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Evolve { unit: 2 });
    let me = g.player(Seat::First);
    assert_eq!(
        me.board
            .iter()
            .filter(|u| u.card == CardId::new(CLAY_GOLEM))
            .count(),
        3,
        "summons one golem, so three"
    );
    assert_eq!(
        g.player(Seat::Second).board.len(),
        0,
        "X=3 destroys both 3/3 followers"
    );
}

// 《文面:90034120》
// 《FAQ:s99nerwk4》の【例1】の4枚をこのターンに破壊された式神として、+12/+12の13/13になる。
#[test]
fn kijin_gains_the_destroyed_shikigami_stats() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![KIJIN], 10, 10));
    common::player_mut(&mut g, Seat::First)
        .tally
        .destroyed_followers_this_turn = vec![
        CardId::new(TENKOU),
        CardId::new(RAVAGE_ONI),
        CardId::new(RAVAGE_ONI),
        CardId::new(KATASHIRO),
    ];
    step(&mut g, &db, Action::Play { hand: 0 });
    let kijin = &g.player(Seat::First).board[0];
    assert_eq!((kijin.atk, kijin.life), (13, 13), "1/1 + 12/12");
    assert!(
        kijin.keywords.contains(Keywords::WARD) && kijin.keywords.contains(Keywords::AURA),
        "ward and aura"
    );
}

// 《文面:11032120》
// 【ファンファーレ】で出した(card:90031120) も、この能力で3ダメージを与える。
#[test]
fn tempest_ruler_damages_when_its_golem_enters() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![TEMPEST_RULER], 6));
    common::player_mut(&mut g, Seat::First).board = vec![earth_sigil_amulet(9001, 1)];
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 5, Keywords::NONE, 0)];

    step(&mut g, &db, Action::Play { hand: 0 });

    let golem = board_unit(&g, Seat::First, GUARDIAN_GOLEM).expect("the summoned golem");
    assert!(golem.keywords.contains(Keywords::WARD));
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        2,
        "the golem entering: 3 damage"
    );
}

// (card:11032120) の【進化時】も、ゴーレムをもう1枚出して3ダメージを与える。
#[test]
fn tempest_ruler_evolve_summons_another_golem() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![TEMPEST_RULER], 6, 10));
    common::player_mut(&mut g, Seat::First).board = vec![earth_sigil_amulet(9001, 2)];
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 10, Keywords::NONE, 0)];

    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Evolve { unit: 1 });

    let me = g.player(Seat::First);
    assert_eq!(
        me.board
            .iter()
            .filter(|u| u.card == CardId::new(GUARDIAN_GOLEM))
            .count(),
        2,
        "one golem from the fanfare and one from the evolve"
    );
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        4,
        "3 damage for each golem"
    );
}

// 《文面:11134110》
//
// 《文面:11134112》
#[test]
fn bergent_festival_turns_onions_into_snowmen_that_grow_on_attack() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![11134110], 6, 10));
    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Evolve { unit: 0 });
    assert_eq!(crest_countdown(&g, Seat::First, 11134112), Some(3));

    step(&mut g, &db, Action::EndTurn);
    step(&mut g, &db, Action::EndTurn);
    let board = &g.player(Seat::First).board;
    assert_eq!(board.len(), 5);
    for u in &board[1..] {
        assert_eq!(u.card.raw(), 90032110);
        assert!(u.tribes.matches(cardsim_core::Tribes::SNOWMAN));
    }

    step(
        &mut g,
        &db,
        Action::Attack {
            attacker: 1,
            target: cardsim_core::Target::Leader,
        },
    );
    let onion = &g.player(Seat::First).board[1];
    assert_eq!((onion.atk, onion.life), (2, 1));
    assert_eq!(g.player(Seat::Second).life, 18);
}
