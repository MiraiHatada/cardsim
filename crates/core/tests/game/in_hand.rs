//! 手札で働く [rule:in-hand.held-at-resolve] ほか。

mod hand_triggers {
    use crate::common::*;
    use cardsim_core::effect::Event;
    use cardsim_core::effect::Target;
    use cardsim_core::{
        Ability, Action, Actor, CardDef, CardId, CardKind, Effect, EvolutionKind, EvolutionMethod,
        Keywords, Seat, Watch, Zone,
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
                Watch::on(Event::Evolved {
                    kind: EvolutionKind::SuperEvolved,
                    method: EvolutionMethod::Either,
                })
                .by(Actor::Ally)
                .at(Zone::HAND)
                .kind(CardKind::Follower),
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
                Watch::on(Event::Evolved {
                    kind: EvolutionKind::SuperEvolved,
                    method: EvolutionMethod::Either,
                })
                .by(Actor::Ally)
                .at(Zone::HAND)
                .kind(CardKind::Follower),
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

    /// 自分のフォロワーの進化に反応する手札の能力は、EPで進化しても効果で進化しても働く [rule:in-hand.evolve]。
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
            .map(|h| h.card().raw())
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

    /// 相手の超進化で手札のカードがキーワードを得る [rule:in-hand.enemy-super-evolve]。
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
            .find(|h| h.card() == CardId::new(MOURNER))
            .expect("mourner");
        assert!(
            in_hand.state().keywords.contains(Keywords::BANE),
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
            .find(|h| h.card() == CardId::new(MOURNER))
            .expect("mourner");
        assert!(!in_hand.state().keywords.contains(Keywords::BANE));
    }
}

mod amulet_engaged_evidence {
    use crate::common::*;
    use cardsim_core::effect::Event;
    use cardsim_core::effect::Target;
    use cardsim_core::{
        Ability, Action, Actor, CardDb, CardDef, CardId, CardKind, Effect, Keywords, Seat, Tribes,
        Trigger, Watch, Zone,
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
                Watch::on(Event::Engaged)
                    .by(Actor::Ally)
                    .at(Zone::HAND)
                    .kind(CardKind::Amulet)
                    .tribe(Tribes::CLUE),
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
                Watch::on(Event::Engaged)
                    .by(Actor::Ally)
                    .at(Zone::HAND)
                    .kind(CardKind::Amulet)
                    .tribe(Tribes::NONE),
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
                let tribes = match card {
                    CLUE_AMULET => Tribes::CLUE,
                    OTHER_AMULET => Tribes::OFFICER,
                    _ => Tribes::NONE,
                };
                make_unit_with_tribes(
                    60 + i as u32,
                    card,
                    CardKind::Amulet,
                    0,
                    0,
                    Keywords::NONE,
                    1,
                    tribes,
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
            assert_eq!((h.state().atk_mod, h.state().life_mod), (0, 1));
        }
        game.step(&db, Action::Engage { unit: 1 }).unwrap();
        let h = &game.player(Seat::First).hand[0];
        assert_eq!((h.state().atk_mod, h.state().life_mod), (1, 1));
    }

    #[test]
    fn non_evidence_act_does_not_fire_the_evidence_trigger() {
        let db = test_db();
        let mut game = game_with(&db, SWAPPER, &[OTHER_AMULET]);
        game.step(&db, Action::Engage { unit: 0 }).unwrap();
        let h = &game.player(Seat::First).hand[0];
        assert_eq!((h.state().atk_mod, h.state().life_mod), (0, 0));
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
                Watch::on(Event::Engaged)
                    .by(Actor::Ally)
                    .at(Zone::HAND)
                    .kind(CardKind::Amulet)
                    .tribe(Tribes::NONE),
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
                Watch::on(Event::Engaged)
                    .by(Actor::Ally)
                    .kind(CardKind::Amulet),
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

    /// アクトの能力で手札に加えたカードは、そのアクトの段では働かない [rule:resolve.queue-order]。
    #[test]
    fn a_card_added_by_the_act_ability_does_not_work_in_that_act_stage() {
        const ACT_ADDER: u32 = 210;
        const ACT_WATCHER: u32 = 211;
        let mut db = test_db();
        db.insert(CardDef {
            id: CardId::new(ACT_ADDER),
            name: "amulet adding a hand watcher".to_string(),
            kind: CardKind::Amulet,
            cost: 0,
            abilities: vec![Ability::new(
                Trigger::Engage(0),
                Effect::AddToHand(CardId::new(ACT_WATCHER), 1.into()),
            )],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(ACT_WATCHER),
            name: "hand watcher of amulet engage".to_string(),
            kind: CardKind::Follower,
            cost: 2,
            atk: 1,
            life: 1,
            abilities: vec![Ability::new(
                Watch::on(Event::Engaged)
                    .by(Actor::Ally)
                    .at(Zone::HAND)
                    .kind(CardKind::Amulet)
                    .tribe(Tribes::NONE),
                Effect::Damage(Target::EnemyLeader, 5.into()),
            )],
            ..Default::default()
        });
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        let me = player_mut(&mut game, Seat::First);
        me.pp = 0;
        me.max_pp = 0;
        me.hand.clear();
        me.board = vec![make_unit(
            60,
            ACT_ADDER,
            CardKind::Amulet,
            0,
            0,
            Keywords::NONE,
            1,
        )];
        game.step(&db, Action::Engage { unit: 0 }).unwrap();
        assert_eq!(
            game.player(Seat::Second).life,
            20,
            "the added watcher did not react to the engage that added it"
        );
        assert!(
            game.player(Seat::First)
                .hand
                .iter()
                .any(|h| h.card() == CardId::new(ACT_WATCHER)),
            "the watcher was added to the hand"
        );
    }
}

mod returned_to_deck {
    use crate::common::*;
    use cardsim_core::effect::Event;
    use cardsim_core::effect::Target;
    use cardsim_core::state::deck_card_cost;
    use cardsim_core::{
        Ability, Action, Actor, CardDb, CardDef, CardId, CardKind, Effect, Game, Keywords,
        ReserveCard, Seat, Trigger, Watch, Zone,
    };

    /// スペル。自分の手札をすべてデッキに戻す。
    const RETURN_ALL: u32 = 950;
    /// フォロワー。手札で働き、プレイのたびにターン終了までコストを-1する。
    const COST_TEMP: u32 = 951;
    /// フォロワー。手札で働き、プレイのたびに+1/+2して攻撃力と体力を入れ替える。
    const STATS_HAND: u32 = 952;
    /// フォロワー。手札で働き、プレイのたびに【突進】を得る。
    const KEYWORD_HAND: u32 = 953;
    /// フォロワー。手札で働き、プレイのたびに能力番号1のテキストを得る。
    const GRANT_HAND: u32 = 954;

    fn test_db() -> CardDb {
        let mut db = db();
        db.insert(CardDef {
            id: CardId::new(RETURN_ALL),
            name: "return all".to_string(),
            kind: CardKind::Spell,
            cost: 0,
            abilities: vec![Ability::new(Trigger::Spell, Effect::HandAllToDeck)],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(COST_TEMP),
            name: "temporary cost down".to_string(),
            kind: CardKind::Follower,
            cost: 5,
            atk: 1,
            life: 1,
            abilities: vec![Ability::new(
                Watch::on(Event::Played).by(Actor::Ally).at(Zone::HAND),
                Effect::ModifyCostUntilEndOfTurn(Target::This, -1),
            )],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(STATS_HAND),
            name: "buff and swap stats".to_string(),
            kind: CardKind::Follower,
            cost: 2,
            atk: 2,
            life: 5,
            abilities: vec![Ability::new(
                Watch::on(Event::Played).by(Actor::Ally).at(Zone::HAND),
                Effect::Seq(vec![
                    Effect::Buff(Target::This, 1, 2),
                    Effect::SwapStats(Target::This),
                ]),
            )],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(KEYWORD_HAND),
            name: "grant rush".to_string(),
            kind: CardKind::Follower,
            cost: 2,
            atk: 2,
            life: 2,
            abilities: vec![Ability::new(
                Watch::on(Event::Played).by(Actor::Ally).at(Zone::HAND),
                Effect::Grant(Target::This, Keywords::RUSH.into()),
            )],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(GRANT_HAND),
            name: "grant text".to_string(),
            kind: CardKind::Follower,
            cost: 2,
            atk: 2,
            life: 2,
            abilities: vec![
                Ability::new(
                    Watch::on(Event::Played).by(Actor::Ally).at(Zone::HAND),
                    Effect::GrantText(Target::This, 1),
                ),
                Ability::granted(
                    Trigger::last_words(),
                    Effect::Damage(Target::EnemyLeader, 1.into()),
                ),
            ],
            ..Default::default()
        });
        db
    }

    fn find_deck_card(game: &Game, card: u32) -> &ReserveCard {
        game.player(Seat::First)
            .deck
            .iter()
            .find(|h| h.card() == CardId::new(card))
            .expect("the card is in the deck")
    }

    /// 処理待ちの間に手札からデッキへ戻ったカードにも、コスト変更・攻撃力と体力の変更・キーワードとテキストの付与が届く [rule:in-hand.held-at-resolve]。
    /// 「ターン終了まで」のコストの変化は、デッキにある間にターンが終わっても消える。
    #[test]
    fn hand_effects_reach_a_card_returned_to_the_deck() {
        let db = test_db();
        let mut game = build_game(&db, [deck(1, 20), deck(1, 20)], 1);
        let me = player_mut(&mut game, Seat::First);
        me.hand = vec![
            make_hand_card(900, RETURN_ALL),
            make_hand_card(901, COST_TEMP),
            make_hand_card(902, STATS_HAND),
            make_hand_card(903, KEYWORD_HAND),
            make_hand_card(904, GRANT_HAND),
        ];
        me.max_pp = 10;
        me.pp = 10;

        game.step(&db, Action::Play { hand: 0 }).expect("play");
        assert!(game.player(Seat::First).hand.is_empty());

        let cost_card = find_deck_card(&game, COST_TEMP);
        assert_eq!(
            deck_card_cost(cost_card, db.get(cost_card.card())),
            4,
            "the temporary cost change reaches the deck"
        );
        let stats_card = find_deck_card(&game, STATS_HAND);
        assert_eq!(
            (stats_card.atk_mod_total(), stats_card.life_mod_total()),
            (5, -2),
            "2/5 -> +1/+2 = 3/7 -> swapped = 7/3"
        );
        let keyword_card = find_deck_card(&game, KEYWORD_HAND);
        assert!(keyword_card.state().keywords.contains(Keywords::RUSH));
        let grant_card = find_deck_card(&game, GRANT_HAND);
        assert_eq!(
            grant_card.granted(),
            &[(CardId::new(GRANT_HAND), 1)],
            "the granted text reaches the deck"
        );

        game.step(&db, Action::EndTurn).expect("end turn");
        let cost_card = find_deck_card(&game, COST_TEMP);
        assert_eq!(
            deck_card_cost(cost_card, db.get(cost_card.card())),
            5,
            "the change until end of turn expires in the deck"
        );
        let stats_card = find_deck_card(&game, STATS_HAND);
        assert_eq!(
            (stats_card.atk_mod_total(), stats_card.life_mod_total()),
            (5, -2),
            "stats stay after the turn ends"
        );
    }
}

mod played_before_crest {
    use crate::common::*;
    use cardsim_core::effect::Event;
    use cardsim_core::effect::Target;
    use cardsim_core::{
        Ability, Action, Actor, CardDb, CardDef, CardId, CardKind, Crest, Effect, Keywords, Seat,
        Trigger, Watch, Zone,
    };

    /// 手札で働き、カードをプレイするたびに相手のフォロワーすべてに1ダメージを与えるフォロワー。
    const HAND_PING: u32 = 960;
    /// 能力のないフォロワー。
    const PLAYED_FOLLOWER: u32 = 961;
    /// 能力のないスペル。
    const PLAYED_SPELL: u32 = 962;
    /// 自分のフォロワーまたはスペルのプレイで、相手のフォロワーすべてを+0/+1するクレスト。
    const CREST_BUFF: u32 = 963;

    fn test_db() -> CardDb {
        let mut db = db();
        db.insert(CardDef {
            id: CardId::new(HAND_PING),
            name: "hand ping".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities: vec![Ability::new(
                Watch::on(Event::Played).by(Actor::Ally).at(Zone::HAND),
                Effect::Damage(Target::EnemyFollowers, 1.into()),
            )],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(PLAYED_FOLLOWER),
            name: "played follower".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(PLAYED_SPELL),
            name: "played spell".to_string(),
            kind: CardKind::Spell,
            cost: 0,
            abilities: vec![Ability::new(Trigger::Spell, Effect::Seq(Vec::new()))],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(CREST_BUFF),
            name: "crest play buff".to_string(),
            kind: CardKind::Crest,
            abilities: vec![
                Ability::new(
                    Watch::on(Event::Played)
                        .by(Actor::OtherAlly)
                        .kind(CardKind::Follower),
                    Effect::Buff(Target::EnemyFollowers, 0, 1),
                ),
                Ability::new(
                    Watch::on(Event::Played)
                        .by(Actor::Ally)
                        .kind(CardKind::Spell),
                    Effect::Buff(Target::EnemyFollowers, 0, 1),
                ),
            ],
            ..Default::default()
        });
        db
    }

    fn game_with(db: &CardDb, played: u32) -> cardsim_core::Game {
        let mut game = build_game(db, [deck(1, 20), deck(1, 20)], 1);
        let me = player_mut(&mut game, Seat::First);
        me.max_pp = 10;
        me.pp = 10;
        me.hand = vec![make_hand_card(900, HAND_PING), make_hand_card(901, played)];
        me.leader_area.crests = vec![Crest {
            id: test_id(800),
            card: CardId::new(CREST_BUFF),
            countdown: None,
            once_used: false,
            options_used: 0,
            seq_step: 0,
        }];
        player_mut(&mut game, Seat::Second).board = vec![make_unit(
            500,
            1,
            CardKind::Follower,
            1,
            1,
            Keywords::NONE,
            0,
        )];
        game
    }

    /// 手札で働く「カードをプレイしたとき」の能力は、同じプレイで働くクレストの「プレイしたとき」の能力より先に働く [rule:in-hand.card-played]。
    /// 手札が先なら1/1の相手フォロワーは破壊される。クレストが先なら+0/+1で生き残る。
    #[test]
    fn card_played_hand_triggers_work_before_a_crests_follower_played_trigger() {
        let db = test_db();
        let mut game = game_with(&db, PLAYED_FOLLOWER);
        game.step(&db, Action::Play { hand: 1 }).expect("play");
        assert!(
            game.player(Seat::Second).board.is_empty(),
            "the hand ping lands before the crest buff"
        );
    }

    /// スペルのプレイでも、手札の「カードをプレイしたとき」がクレストの「スペルをプレイしたとき」より先に働く [rule:in-hand.card-played] [rule:in-hand.card-played-before-spell-played]。
    #[test]
    fn card_played_hand_triggers_work_before_a_crests_spell_played_trigger() {
        let db = test_db();
        let mut game = game_with(&db, PLAYED_SPELL);
        game.step(&db, Action::Play { hand: 1 }).expect("play");
        assert!(
            game.player(Seat::Second).board.is_empty(),
            "the hand ping lands before the crest buff"
        );
    }
}

mod stage_order {
    use crate::common::*;
    use cardsim_core::effect::Event;
    use cardsim_core::effect::Target;
    use cardsim_core::{
        Ability, Action, Actor, CardDb, CardDef, CardId, CardKind, Effect, Keywords, Seat, Trigger,
        TurnSide, Watch, Zone,
    };

    /// 手札の能力が参照するフォロワー。
    const NAMED: u32 = 970;
    /// 手札で働く。指定のフォロワーが場に出たとき、相手のフォロワーに1ダメージ。
    const HAND_ENTER_PING: u32 = 971;
    /// 場で働く。自分のフォロワーが場に出たとき、相手のフォロワーを+0/+1する。
    const BOARD_ENTER_BUFF: u32 = 972;
    /// 手札の能力が参照するフォロワーを出すスペル。
    const SUMMON_NAMED: u32 = 973;
    /// 手札で働く。自分のターン終了時に相手のフォロワーに1ダメージ。
    const HAND_END_PING: u32 = 974;
    /// 場で働く。自分のターン終了時に相手のフォロワーを+0/+1する。
    const BOARD_END_BUFF: u32 = 975;

    fn test_db() -> CardDb {
        let mut db = db();
        let follower = |id: u32, abilities: Vec<Ability>| CardDef {
            id: CardId::new(id),
            name: format!("stage test follower {id}"),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities,
            ..Default::default()
        };
        db.insert(follower(NAMED, Vec::new()));
        db.insert(follower(
            HAND_ENTER_PING,
            vec![Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .at(Zone::HAND)
                    .card(CardId::new(NAMED)),
                Effect::Damage(Target::EnemyFollowers, 1.into()),
            )],
        ));
        db.insert(follower(
            BOARD_ENTER_BUFF,
            vec![Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::OtherAlly)
                    .kind(CardKind::Follower),
                Effect::Buff(Target::EnemyFollowers, 0, 1),
            )],
        ));
        db.insert(CardDef {
            id: CardId::new(SUMMON_NAMED),
            name: "stage test summon spell".to_string(),
            kind: CardKind::Spell,
            cost: 0,
            abilities: vec![Ability::new(
                Trigger::Spell,
                Effect::Summon(CardId::new(NAMED), 1.into()),
            )],
            ..Default::default()
        });
        db.insert(follower(
            HAND_END_PING,
            vec![Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)).at(Zone::HAND),
                Effect::Damage(Target::EnemyFollowers, 1.into()),
            )],
        ));
        db.insert(follower(
            BOARD_END_BUFF,
            vec![Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Effect::Buff(Target::EnemyFollowers, 0, 1),
            )],
        ));
        db
    }

    fn enemy_one_one(game: &mut cardsim_core::Game) {
        player_mut(game, Seat::Second).board = vec![make_unit(
            500,
            1,
            CardKind::Follower,
            1,
            1,
            Keywords::NONE,
            0,
        )];
    }

    /// 指定のカードが場に出たとき、手札の能力が場のカードの能力より先に働く [rule:resolve.same-trigger-order]。
    /// 手札が先なら1/1の相手フォロワーは破壊される。場のカードが先なら+0/+1で生き残る。
    #[test]
    fn a_hand_enter_trigger_works_before_a_board_enter_trigger() {
        let db = test_db();
        let mut game = build_game(&db, [deck(1, 20), deck(1, 20)], 1);
        let me = player_mut(&mut game, Seat::First);
        me.pp = 0;
        me.max_pp = 0;
        me.hand = vec![
            make_hand_card(900, HAND_ENTER_PING),
            make_hand_card(901, SUMMON_NAMED),
        ];
        me.board = vec![make_unit(
            600,
            BOARD_ENTER_BUFF,
            CardKind::Follower,
            1,
            1,
            Keywords::NONE,
            0,
        )];
        enemy_one_one(&mut game);
        let summon = game
            .player(Seat::First)
            .hand
            .iter()
            .position(|h| h.card() == CardId::new(SUMMON_NAMED))
            .expect("the spell is in the hand");
        game.step(&db, Action::Play { hand: summon }).expect("play");
        assert!(
            game.player(Seat::Second).board.is_empty(),
            "the hand ping lands before the board buff"
        );
    }

    /// ターン終了時は手札の能力が場のカードの能力より先に働く [rule:resolve.same-trigger-order]。
    /// 手札が先なら1/1の相手フォロワーは破壊される。場のカードが先なら+0/+1で生き残る。
    #[test]
    fn a_hand_turn_end_trigger_works_before_a_board_turn_end_trigger() {
        let db = test_db();
        let mut game = build_game(&db, [deck(1, 20), deck(1, 20)], 1);
        let me = player_mut(&mut game, Seat::First);
        me.hand = vec![make_hand_card(900, HAND_END_PING)];
        me.board = vec![make_unit(
            600,
            BOARD_END_BUFF,
            CardKind::Follower,
            1,
            1,
            Keywords::NONE,
            0,
        )];
        enemy_one_one(&mut game);
        game.step(&db, Action::EndTurn).expect("end turn");
        assert!(
            game.player(Seat::Second).board.is_empty(),
            "the hand ping lands before the board buff"
        );
    }
}
