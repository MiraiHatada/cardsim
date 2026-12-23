//! 進化：【進化時】【超進化時】の対象の選択と、進化したフォロワーの働き。

use super::*;
use crate::common;
use cardsim_core::{Evolution, Phase};

// 《文面:10032110》
// 超進化時の対象は進化を選んだ時点で選ぶ [rule:choose.timing]。
#[test]
fn remirami_super_evolve_evolves_a_golem() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![REMIRAMI], 10));
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.board = vec![unit_with_tribes(
            9001,
            GUARDIAN_GOLEM,
            3,
            3,
            Keywords::NONE,
            1,
            cardsim_core::Tribes::from_id(12),
        )];
        me.turns_taken = 7;
        me.sep = 2;
    }
    let slot = hand_index(&g, REMIRAMI);
    step(&mut g, &db, Action::Play { hand: slot });
    step(&mut g, &db, Action::SuperEvolve { unit: 1 });
    assert_eq!(g.phase, Phase::Choosing(Seat::First));
    step(&mut g, &db, Action::Choose(Pick::Ally(0)));

    let golem = &g.player(Seat::First).board[0];
    assert_eq!(golem.card, CardId::new(GUARDIAN_GOLEM));
    assert_eq!(golem.evolution, Evolution::Evolved);
    assert_eq!(
        (golem.atk, golem.life),
        (3 + 2 + 3, 3 + 2 + 3),
        "evolution +2/+2 and +3/+3"
    );
}

// 《文面:10932110》
// 【エンハンス_8】では3枚出て【守護】を持ち、進化時は選んだ1枚だけに【必殺】を与える。
#[test]
fn researcher_evolve_picks_an_immersive_subject() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![RESEARCHER], 10));
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.board = vec![unit(9001, IMMERSIVE_SUBJECT, 2, 2, Keywords::NONE, 1)];
        me.turns_taken = 5;
        me.ep = 2;
    }
    // 10 PPあるので【エンハンス_8】。(card:10931110) 3枚（【守護】つき）。
    let slot = hand_index(&g, RESEARCHER);
    step(&mut g, &db, Action::Play { hand: slot });
    {
        let me = g.player(Seat::First);
        let subjects: Vec<_> = me
            .board
            .iter()
            .filter(|u| u.card == CardId::new(IMMERSIVE_SUBJECT))
            .collect();
        assert_eq!(subjects.len(), 4, "the first one + 3");
        assert_eq!(
            subjects
                .iter()
                .filter(|u| u.keywords.contains(Keywords::WARD))
                .count(),
            3,
            "the three from enhance 8 have ward"
        );
    }
    step(&mut g, &db, Action::Evolve { unit: 1 });
    step(&mut g, &db, Action::Choose(Pick::Ally(0)));

    let me = g.player(Seat::First);
    assert!(
        me.board[0].keywords.contains(Keywords::BANE),
        "the chosen subject has bane"
    );
    assert!(
        !me.board[2].keywords.contains(Keywords::BANE),
        "the unchosen subject stays"
    );
}

/// (card:10432120) の【土の秘術_2】で2体が進化すると、手札のカードの奥義ゲージが+2される [rule:evolve.counts-all] [rule:ougi.in-hand-only] 《カードQ&A:10432120》。
#[test]
fn mireille_rizet_evolves_both_and_adds_two_to_the_gauge() {
    let db = common::card_db();
    let mireille_rizet = 10432120;
    let mut g = setup(&db, &Setup::main(vec![mireille_rizet, NOVA], 5));
    common::player_mut(&mut g, Seat::First).board = vec![earth_sigil_amulet(9001, 2)];

    step(&mut g, &db, Action::Play { hand: 0 });

    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 2);
    assert!(
        me.board
            .iter()
            .all(|u| u.card == CardId::new(mireille_rizet) && u.evolution == Evolution::Evolved),
        "both Mireille & Rizet evolve"
    );
    assert_eq!(me.hand.len(), 1);
    assert_eq!(me.hand[0].card(), CardId::new(NOVA));
    assert_eq!(
        me.hand[0].state().evolutions_seen,
        2,
        "two evolutions add +2 to the gauge"
    );
}

// (card:10431120) の【進化時】で得る「攻撃できない」はターン終了後も永続し、進化・超進化しても攻撃制限が優先される [rule:grant.cannot-attack-vs-super]。
#[test]
fn homeroom_cannot_attack_even_after_super_evolving_and_the_next_turn() {
    let db = common::card_db();
    for super_evolve in [false, true] {
        let mut g = common::init_game(&db);
        {
            let me = common::player_mut(&mut g, Seat::First);
            me.pp = 10;
            me.max_pp = 10;
            me.turns_taken = 7;
            me.ep = 2;
            me.sep = 2;
            me.board = vec![common::make_unit(
                9001,
                HOMEROOM,
                CardKind::Follower,
                1,
                1,
                Keywords::NONE,
                0,
            )];
        }
        if super_evolve {
            g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
        } else {
            g.step(&db, Action::Evolve { unit: 0 }).unwrap();
        }
        let u = &g.player(Seat::First).board[0];
        assert!(u.keywords.contains(Keywords::CANNOT_ATTACK));
        assert!(
            !g.legal_actions(&db)
                .iter()
                .any(|a| matches!(a, Action::Attack { attacker: 0, .. })),
            "it cannot attack right after evolving"
        );
        g.step(&db, Action::EndTurn).unwrap();
        g.step(&db, Action::EndTurn).unwrap();
        let u = &g.player(Seat::First).board[0];
        assert!(u.keywords.contains(Keywords::CANNOT_ATTACK));
        assert!(
            !g.legal_actions(&db)
                .iter()
                .any(|a| matches!(a, Action::Attack { attacker: 0, .. })),
            "the attack restriction stays after the turn ends"
        );
    }
}

// 《文面:10533110》
#[test]
fn governor_super_evolve_grants_storm_to_one_golem() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![GOVERNOR], 10, 7));
    let slot = hand_index(&g, GOVERNOR);
    step(&mut g, &db, Action::Play { hand: slot });
    step(&mut g, &db, Action::SuperEvolve { unit: 0 });
    step(&mut g, &db, Action::Choose(Pick::Ally(1)));

    let me = g.player(Seat::First);
    assert_eq!(
        me.board[1].card,
        CardId::new(GUARDIAN_GOLEM),
        "the fanfare put two Guardian Golems on the board"
    );
    assert!(me.board[1].keywords.contains(Keywords::STORM));
    assert!(
        !me.board[2].keywords.contains(Keywords::STORM),
        "only the chosen golem gets Storm"
    );
}
