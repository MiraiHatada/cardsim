//! 手札で働く [rule:in-hand.must-be-in-hand] ほか。

mod hand_triggers {
    use crate::common::*;
    use cardsim_core::effect::Target;
    use cardsim_core::{
        Ability, Action, CardDef, CardId, CardKind, Effect, Keywords, Seat, Trigger,
    };

    #[test]
    fn hand_trigger_skipped_after_the_card_left_the_hand() {
        let mut db = db();
        // カードID901：味方が超進化したときに手札すべてを捨てる。
        db.insert(CardDef {
            id: CardId::new(901),
            name: "discarder".to_string(),
            kind: CardKind::Spell,
            cost: 9,
            abilities: vec![Ability::new(
                Trigger::InHandAllySuperEvolved,
                Effect::DiscardHand,
            )],
            ..Default::default()
        });
        // カードID902：相手のリーダーへ5ダメージ。だが先に捨てられる。
        db.insert(CardDef {
            id: CardId::new(902),
            name: "pinger".to_string(),
            kind: CardKind::Spell,
            cost: 9,
            abilities: vec![Ability::new(
                Trigger::InHandAllySuperEvolved,
                Effect::Damage(Target::EnemyLeader, 5.into()),
            )],
            ..Default::default()
        });

        let run = |hand: &[u32]| {
            let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
            let p1 = player_mut(&mut game, Seat::First);
            p1.turns_taken = 7;
            p1.hand = hand
                .iter()
                .enumerate()
                .map(|(i, &c)| make_hand_card(500 + i as u32, c))
                .collect();
            p1.board.push(make_unit(
                101,
                2,
                CardKind::Follower,
                2,
                2,
                Keywords::NONE,
                0,
            ));
            game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
            game.player(Seat::Second).life
        };
        let full = run(&[]);
        assert_eq!(run(&[902]), full - 5, "the trigger works from the hand");
        assert_eq!(
            run(&[901, 902]),
            full,
            "discarded before its trigger resolved"
        );
    }
}

mod zone_moves {
    use crate::cards::zone_moves::*;

    use cardsim_core::{Action, Seat};

    #[test]
    fn in_hand_turn_end_fires_on_own_turn_end_only() {
        let db = mech_db();
        let mut g = setup(&db, &[HAND_END]);
        g.step(&db, Action::EndTurn).unwrap();
        assert_eq!(cost_of(&g, &db, HAND_END), 4);
        g.step(&db, Action::EndTurn).unwrap();
        assert_eq!(
            cost_of(&g, &db, HAND_END),
            4,
            "not on the opponent's turn end"
        );
    }

    #[test]
    fn in_hand_evolved_fires_for_ep_and_effect_evolutions() {
        let db = mech_db();
        let mut g = setup(&db, &[HAND_EVOLVED, EVOLVE_ALL]);
        let me = player_mut(&mut g, Seat::First);
        me.turns_taken = 5;
        me.board = vec![unit(600, 2, 2), unit(601, 2, 2)];
        g.step(&db, Action::Evolve { unit: 0 }).unwrap();
        assert_eq!(cost_of(&g, &db, HAND_EVOLVED), 4);
        play(&mut g, &db, 1);
        assert_eq!(cost_of(&g, &db, HAND_EVOLVED), 3);
    }

    #[test]
    fn in_hand_card_played_lasts_until_end_of_turn() {
        let db = mech_db();
        let mut g = setup(&db, &[HAND_PLAYED, 1, 1]);
        play(&mut g, &db, 1);
        play(&mut g, &db, 1);
        assert_eq!(cost_of(&g, &db, HAND_PLAYED), 3);
        g.step(&db, Action::EndTurn).unwrap();
        assert_eq!(cost_of(&g, &db, HAND_PLAYED), 5);
    }

    /// 手札で働く、味方のプレイを契機にする能力は、プレイしたカードの能力の後に働く [rule:in-hand.card-played]。
    /// プレイしたスペルの効果はその時点のコストを見るので、まだコストの下がっていない手札のカードは変身せず、その後にコストが下がる。
    #[test]
    fn in_hand_card_played_waits_for_the_played_cards_ability() {
        let db = mech_db();
        let mut g = setup(&db, &[TRANSFORM_CHEAP, COSTLY]);
        play(&mut g, &db, 0);
        let hand: Vec<u32> = g
            .player(Seat::First)
            .hand
            .iter()
            .map(|h| h.card.raw())
            .collect();
        assert_eq!(
            hand,
            vec![COSTLY],
            "the played card's effect runs before the in-hand trigger"
        );
        assert_eq!(
            cost_of(&g, &db, COSTLY),
            2,
            "the in-hand trigger lowers the cost after the played card's effect"
        );
    }
}

mod watchers {
    use crate::cards::watchers::*;

    use cardsim_core::{Action, CardId, Keywords, Phase, Seat};

    // ----- 手札で働く。相手フォロワーが超進化するたび ---------------------

    #[test]
    fn the_enemy_super_evolution_gives_the_keyword_in_the_hand() {
        let db = watchers_db();
        let mut g = start(&db, &[MOURNER, 1, 2, 3]);
        add_unit(&mut g, Seat::Second, 50, 2, 2, 2);
        // 相手のターンにして、SEPで超進化させる。
        g.phase = Phase::Main(Seat::Second);
        g.turn = 8;
        let opp = player_mut(&mut g, Seat::Second);
        opp.turns_taken = 6;
        opp.sep = 2;
        opp.pp = 10;
        opp.max_pp = 10;
        g.step(&db, Action::SuperEvolve { unit: 0 })
            .expect("super evolve");
        let in_hand = g
            .player(Seat::First)
            .hand
            .iter()
            .find(|h| h.card == CardId::new(MOURNER))
            .expect("mourner");
        assert!(
            in_hand.state.keywords.contains(Keywords::BANE),
            "gets bane from the opponent's super evolution"
        );
    }

    #[test]
    fn an_own_super_evolution_does_not() {
        // 《FAQ:4bfhklggc》：(card:10303110) は「相手のフォロワー」が超進化したときだけ。
        let db = watchers_db();
        let mut g = start(&db, &[MOURNER, 1, 2, 3]);
        add_unit(&mut g, Seat::First, 50, 2, 2, 2);
        let me = player_mut(&mut g, Seat::First);
        me.turns_taken = 7;
        me.sep = 2;
        g.turn = 7;
        g.step(&db, Action::SuperEvolve { unit: 0 })
            .expect("super evolve");
        let in_hand = g
            .player(Seat::First)
            .hand
            .iter()
            .find(|h| h.card == CardId::new(MOURNER))
            .expect("mourner");
        assert!(!in_hand.state.keywords.contains(Keywords::BANE));
    }
}

mod amulet_engaged_evidence {
    use crate::common::*;
    use cardsim_core::effect::Target;
    use cardsim_core::{
        Ability, Action, CardDb, CardDef, CardId, CardKind, Effect, Keywords, Seat, Tribes, Trigger,
    };

    const SWAPPER: u32 = 201;
    const ANY_COST: u32 = 202;
    const CLUE_AMULET: u32 = 203;
    const OTHER_AMULET: u32 = 204;

    /// 手札で働き、証拠タイプのアミュレットのアクトで値を交換して+1/+0するカードと、タイプを絞らない同じ形のカードを持つDB。
    fn test_db() -> CardDb {
        let mut db = crate::common::db();
        db.insert(CardDef {
            id: CardId::new(SWAPPER),
            name: "hand swapper".to_string(),
            kind: CardKind::Follower,
            cost: 2,
            atk: 2,
            life: 1,
            abilities: vec![Ability::new(
                Trigger::InHandAllyAmuletEngaged(Tribes::CLUE),
                Effect::Seq(vec![
                    Effect::SwapStats(Target::This),
                    Effect::Buff(Target::This, 1, 0),
                ]),
            )],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(ANY_COST),
            name: "any amulet cost down".to_string(),
            kind: CardKind::Follower,
            cost: 4,
            atk: 1,
            life: 1,
            abilities: vec![Ability::new(
                Trigger::InHandAllyAmuletEngaged(Tribes::NONE),
                Effect::ModifyCost(Target::This, -1),
            )],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(CLUE_AMULET),
            name: "clue amulet".to_string(),
            kind: CardKind::Amulet,
            cost: 0,
            tribes: Tribes::CLUE,
            abilities: vec![Ability::new(Trigger::Engage(0), Effect::Seq(vec![]))],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(OTHER_AMULET),
            name: "officer amulet".to_string(),
            kind: CardKind::Amulet,
            cost: 0,
            tribes: Tribes::OFFICER,
            abilities: vec![Ability::new(Trigger::Engage(0), Effect::Seq(vec![]))],
            ..Default::default()
        });
        db
    }

    fn game_with(db: &CardDb, hand_card: u32, amulets: &[u32]) -> cardsim_core::Game {
        let mut game = build_game(db, [deck(1, 40), deck(1, 40)], 1);
        let p = player_mut(&mut game, Seat::First);
        p.pp = 0;
        p.max_pp = 0;
        p.hand = vec![make_hand_card(50, hand_card)];
        p.board = amulets
            .iter()
            .enumerate()
            .map(|(i, &card)| {
                make_unit(
                    60 + i as u32,
                    card,
                    CardKind::Amulet,
                    0,
                    0,
                    Keywords::NONE,
                    1,
                )
            })
            .collect();
        game
    }

    /// 1回目は2/1 → 1/2 → +1/+0で2/2（体力の変化だけ+1）。2回目は2/2 → 2/2 → +1/+0で3/2（攻撃力の変化が+1、体力の変化は+1のまま）。
    #[test]
    fn evidence_act_swaps_hand_stats_then_adds_one_attack() {
        let db = test_db();
        let mut game = game_with(&db, SWAPPER, &[CLUE_AMULET, CLUE_AMULET]);
        game.step(&db, Action::Engage { unit: 0 }).unwrap();
        {
            let h = &game.player(Seat::First).hand[0];
            assert_eq!((h.state.atk_mod, h.state.life_mod), (0, 1));
        }
        game.step(&db, Action::Engage { unit: 1 }).unwrap();
        let h = &game.player(Seat::First).hand[0];
        assert_eq!((h.state.atk_mod, h.state.life_mod), (1, 1));
    }

    #[test]
    fn non_evidence_act_does_not_fire_the_evidence_trigger() {
        let db = test_db();
        let mut game = game_with(&db, SWAPPER, &[OTHER_AMULET]);
        game.step(&db, Action::Engage { unit: 0 }).unwrap();
        let h = &game.player(Seat::First).hand[0];
        assert_eq!((h.state.atk_mod, h.state.life_mod), (0, 0));
    }

    #[test]
    fn an_unfiltered_hand_trigger_still_fires_for_any_amulet() {
        let db = test_db();
        let mut game = game_with(&db, ANY_COST, &[OTHER_AMULET]);
        game.step(&db, Action::Engage { unit: 0 }).unwrap();
        let def = db.get(CardId::new(ANY_COST));
        let h = &game.player(Seat::First).hand[0];
        assert_eq!(h.cost(def), 3, "4 - 1");
    }

    /// アクトしたとき、手札で働く能力は場のカードの同じ契機の能力より先に働く [rule:in-hand.act]。
    /// 手札の能力は相手の全フォロワーへ1点、場の能力は相手の全フォロワーの体力を1上げる。
    /// 手札が先なら体力1の相手は死に、場が先なら体力2になって生き残る。
    #[test]
    fn a_hand_act_trigger_resolves_before_a_board_one() {
        const HAND_PINGER: u32 = 205;
        const BOARD_SHIELDER: u32 = 206;
        let mut db = test_db();
        db.insert(CardDef {
            id: CardId::new(HAND_PINGER),
            name: "hand pinger".to_string(),
            kind: CardKind::Follower,
            cost: 4,
            atk: 1,
            life: 1,
            abilities: vec![Ability::new(
                Trigger::InHandAllyAmuletEngaged(Tribes::NONE),
                Effect::Damage(Target::EnemyFollowers, 1.into()),
            )],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(BOARD_SHIELDER),
            name: "board shielder".to_string(),
            kind: CardKind::Follower,
            cost: 2,
            atk: 1,
            life: 5,
            abilities: vec![Ability::new(
                Trigger::AllyAmuletEngaged,
                Effect::Buff(Target::EnemyFollowers, 0, 1),
            )],
            ..Default::default()
        });
        let mut game = game_with(&db, HAND_PINGER, &[OTHER_AMULET]);
        player_mut(&mut game, Seat::First).board.push(make_unit(
            70,
            BOARD_SHIELDER,
            CardKind::Follower,
            1,
            5,
            Keywords::NONE,
            1,
        ));
        player_mut(&mut game, Seat::Second).board = vec![make_unit(
            80,
            1,
            CardKind::Follower,
            1,
            1,
            Keywords::NONE,
            1,
        )];
        game.step(&db, Action::Engage { unit: 0 }).unwrap();
        assert!(
            game.player(Seat::Second).board.is_empty(),
            "the hand ping lands before the board buff"
        );
    }
}
