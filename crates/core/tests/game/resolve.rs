//! 効果の処理 [rule:resolve.queue-order] ほか。

mod ordering {
    use crate::cards::ordering::*;
    use cardsim_core::effect::Target;
    use cardsim_core::{CardId, Effect, Seat};

    // ----- ラストワード ---------------------------------------------------------

    /// 能力の最初の段で破壊されたフォロワーのラストワードは能力全体の後に働くので、後の段がしたことを参照する [rule:resolve.queue-order]。
    #[test]
    fn last_words_wait_for_the_rest_of_the_ability() {
        let db = order_db(Effect::Seq(vec![
            Effect::Destroy(Target::AllyFollowers),
            Effect::Summon(CardId::new(PLAIN), 1.into()),
        ]));
        let mut g = setup(&db);
        player_mut(&mut g, Seat::First).board = vec![unit(600, LW_BUFFER)];
        cast(&mut g, &db);
        let board = &g.player(Seat::First).board;
        assert_eq!(board.len(), 1);
        assert_eq!(board[0].card, CardId::new(PLAIN));
        assert_eq!(
            board[0].atk, 3,
            "the last words buff waits, so the follower summoned by the later step is buffed too"
        );
    }

    /// 「能力すべてを失う」の前に処理待ちに入った能力は働く [rule:resolve.queued-after-silence]。
    /// 働くかどうかは、働くときではなく処理待ちに入れるときに判定する。
    #[test]
    fn an_ability_queued_before_the_loss_still_works() {
        let db = order_db(Effect::Seq(vec![
            Effect::Summon(CardId::new(PLAIN), 1.into()),
            Effect::LoseAbilities(Target::AllyFollowers),
        ]));
        let mut g = setup(&db);
        player_mut(&mut g, Seat::First).board = vec![unit(600, ENTER_BUFFER)];
        cast(&mut g, &db);
        let board = &g.player(Seat::First).board;
        let watcher = board
            .iter()
            .find(|u| u.card == CardId::new(ENTER_BUFFER))
            .expect("the watcher survives");
        assert!(watcher.lost_all_abilities(&db));
        assert_eq!(
            watcher.atk, 4,
            "the trigger was queued before the loss, so it still works"
        );
    }

    /// 処理待ちは後ろに積み、前から1つずつ解決する [rule:resolve.queue-order]。
    /// ある能力の解決中に働いた能力は、その時点ですでに待っている能力の後ろに並ぶ。
    ///
    /// 2体が同時に破壊され、先に積まれたラストワードが `ENTER_GROWER` を出し、その「場に出たとき」が働く。
    /// 後ろにいた `LW_SETTER` のラストワードが先に解決して4/4にし、その後の「場に出たとき」が+1/+1するので5/5。
    /// 後から働いた能力をその場で解決するなら4/4、後ろから取るなら4/4を通らず3/3になる。
    #[test]
    fn a_triggered_ability_waits_behind_the_abilities_already_waiting() {
        let db = order_db(Effect::Destroy(Target::AllyFollowers));
        let mut g = setup(&db);
        player_mut(&mut g, Seat::First).board = vec![unit(600, LW_SUMMONER), unit(601, LW_SETTER)];
        cast(&mut g, &db);
        let board = &g.player(Seat::First).board;
        let grower = board
            .iter()
            .find(|u| u.card == CardId::new(ENTER_GROWER))
            .expect("the last words summons the grower");
        assert_eq!(
            (grower.atk, grower.life),
            (5, 5),
            "the queued last words of the setter runs before the grower's enter trigger"
        );
    }
}

mod primitives {
    use crate::cards::primitives::*;
    use cardsim_core::effect::Target;
    use cardsim_core::{Action, CardKind, ChoiceFilter, Effect, Keywords, Pick, Seat};

    #[test]
    fn board_wide_damage_and_negative_buffs_kill_immediately() {
        // すべてのフォロワーに2ダメージ、次に相手のフォロワーに-2/-2、自分のフォロワーに+1/+1。
        // 1つ目の段を生き残ったものだけが、後の段の変更を受ける [rule:resolve.die-at-once]。
        let db = spell_db(
            Effect::Seq(vec![
                Effect::Damage(Target::AllFollowers, 2.into()),
                Effect::Buff(Target::EnemyFollowers, 0, -2),
                Effect::Buff(Target::AllyFollowers, 1, 1),
            ]),
            None,
        );
        let mut g = setup(&db, 0);
        player_mut(&mut g, Seat::First).board = vec![
            make_unit(600, 2, CardKind::Follower, 1, 2, Keywords::NONE, 0),
            make_unit(601, 2, CardKind::Follower, 1, 3, Keywords::NONE, 0),
        ];
        enemy(
            &mut g,
            &[(500, 2, 3, Keywords::NONE), (501, 2, 5, Keywords::NONE)],
        );
        cast(&mut g, &db);
        let mine: Vec<_> = g.player(Seat::First).board.iter().map(|u| u.id.0).collect();
        assert_eq!(mine, vec![test_id(601).0]);
        assert_eq!(g.player(Seat::First).board[0].life, 2);
        let theirs: Vec<_> = g
            .player(Seat::Second)
            .board
            .iter()
            .map(|u| u.life)
            .collect();
        assert_eq!(
            theirs,
            vec![1],
            "3-life dies to 2 + (-2), 5-life is left with 1"
        );
    }

    /// -X/-Yで体力が0になったフォロワーは、ダメージと同じくその時点ですぐ破壊される [rule:resolve.die-at-once-debuff]。
    /// 同じ能力の後の段で体力を戻しても、破壊されたカードは戻らない。
    #[test]
    fn a_debuff_that_reaches_zero_life_destroys_at_that_step() {
        let db = spell_db(
            Effect::Seq(vec![
                Effect::Buff(Target::Chosen(0), 0, -2),
                Effect::Buff(Target::Chosen(0), 0, 2),
            ]),
            Some(ChoiceFilter::EnemyFollower),
        );
        let mut g = setup(&db, 0);
        enemy(&mut g, &[(500, 2, 2, Keywords::NONE)]);
        cast(&mut g, &db);
        g.step(&db, Action::Choose(Pick::Enemy(0)))
            .expect("choose the enemy follower");
        assert!(
            g.player(Seat::Second).board.is_empty(),
            "the follower killed by the debuff is not buffed back"
        );
        assert_eq!(g.player(Seat::Second).cemetery, 1);
    }
}

mod rulings {
    use crate::cards::rulings::*;

    use cardsim_core::Seat;

    /// 解決する時点で場を離れているカードの能力は働かない [rule:resolve.left-field]。
    /// 相手フォロワーの登場で働く(card:10224120) は、出たフォロワーのファンファーレで破壊されると働かない。
    #[test]
    fn abilities_of_cards_that_left_the_board_do_not_work() {
        let db = faq_db();
        let mut g = setup(&db, &[FANFARE_WIPE]);
        player_mut(&mut g, Seat::Second)
            .board
            .push(unit(20, ENEMY_ENTERS_PING, 1, 1));
        play(&mut g, &db, 0);
        assert!(g.player(Seat::Second).board.is_empty());
        assert_eq!(g.player(Seat::First).life, 20);
    }
}

mod text_order {
    use crate::cards::rulings::*;

    use cardsim_core::Seat;

    /// 能力の段は文面の上から順に働く。満タンのリーダーを2回復してから1ダメージ与えると体力は19で、逆の順なら20のまま [rule:resolve.text-order]。
    #[test]
    fn the_steps_of_an_ability_run_from_the_top_of_the_text() {
        let db = faq_db();
        let mut g = setup(&db, &[HEAL_THEN_HURT]);
        play(&mut g, &db, 0);
        assert_eq!(g.player(Seat::First).life, 19);
    }
}

mod hand_groups {
    use crate::common::*;
    use cardsim_core::effect::Event;
    use cardsim_core::effect::Target;
    use cardsim_core::{
        Ability, Action, Actor, CardDef, CardId, CardKind, ChoiceFilter, Effect, EvolutionKind,
        EvolutionMethod, Keywords, Pick, Seat, Trigger, Watch, Zone,
    };

    /// 手札で働く同じ契機の能力はまとめて並べる [rule:resolve.hand-trigger-group]。
    /// グループの中の能力が積んだ項目は、グループの残りの能力の後に解決する。
    /// 手札の1枚目が場のフォロワーを破壊し、その【ラストワード】が2枚目の能力が場に出したフォロワーを強化する（先に解決していれば強化されない）。
    #[test]
    fn an_item_queued_by_the_group_waits_for_the_rest_of_the_group() {
        let mut db = db();
        db.insert(CardDef {
            id: CardId::new(910),
            name: "hand destroyer".to_string(),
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
                Effect::Destroy(Target::AllyFollowers),
            )],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(911),
            name: "hand summoner".to_string(),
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
                Effect::Summon(CardId::new(1), 1.into()),
            )],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(912),
            name: "bomb".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities: vec![Ability::new(
                Trigger::last_words(),
                Effect::Buff(Target::AllyFollowers, 1, 1),
            )],
            ..Default::default()
        });
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        let me = player_mut(&mut game, Seat::First);
        me.turns_taken = 7;
        me.hand = vec![make_hand_card(500, 910), make_hand_card(501, 911)];
        me.board = vec![
            make_unit(100, 2, CardKind::Follower, 2, 2, Keywords::NONE, 0),
            make_unit(101, 912, CardKind::Follower, 1, 1, Keywords::NONE, 0),
        ];

        game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();

        let summoned = game
            .player(Seat::First)
            .board
            .iter()
            .find(|u| u.card == CardId::new(1))
            .expect("the second hand card summons a follower");
        assert_eq!(
            summoned.atk, 2,
            "the last words waits for the summon, so it buffs the summoned follower"
        );
    }

    /// 積んだ後に手札で変身したカードは、グループの解決で働かない [rule:transform.in-hand-new]。
    /// 変身したカードは新しいIDになるので、スナップショットのIDのカードはもう手札に無い。
    #[test]
    fn a_card_that_transformed_in_the_hand_does_not_work() {
        let mut db = db();
        db.insert(CardDef {
            id: CardId::new(920),
            name: "transforming hand card".to_string(),
            kind: CardKind::Spell,
            cost: 9,
            abilities: vec![
                Ability::new(
                    Watch::on(Event::Evolved {
                        kind: EvolutionKind::SuperEvolved,
                        method: EvolutionMethod::Either,
                    })
                    .by(Actor::Ally)
                    .at(Zone::HAND)
                    .kind(CardKind::Follower),
                    Effect::TransformThis(CardId::new(921)),
                ),
                Ability::new(
                    Watch::on(Event::Evolved {
                        kind: EvolutionKind::SuperEvolved,
                        method: EvolutionMethod::Either,
                    })
                    .by(Actor::Ally)
                    .at(Zone::HAND)
                    .kind(CardKind::Follower),
                    Effect::Damage(Target::EnemyLeader, 3.into()),
                ),
            ],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(921),
            name: "transformed".to_string(),
            kind: CardKind::Spell,
            cost: 9,
            ..Default::default()
        });
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        let me = player_mut(&mut game, Seat::First);
        me.turns_taken = 7;
        me.hand = vec![make_hand_card(500, 920)];
        me.board = vec![make_unit(
            100,
            1,
            CardKind::Follower,
            1,
            1,
            Keywords::NONE,
            0,
        )];

        game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();

        assert!(
            game.player(Seat::First)
                .hand
                .iter()
                .any(|h| h.card() == CardId::new(921)),
            "the card transformed in the hand"
        );
        assert_eq!(
            game.player(Seat::Second).life,
            20,
            "the transformed card is a new identity, so the old card's second ability does not work"
        );
    }

    /// 【スペルブースト時】は、積んだ後にデッキへ戻したカードでも働く [rule:resolve.queue-order]。
    #[test]
    fn a_spellboosted_ability_works_from_the_deck() {
        let mut db = db();
        db.insert(CardDef {
            id: CardId::new(930),
            name: "return hand".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![Ability::new(Trigger::Spell, Effect::HandAllToDeck)],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(931),
            name: "spellboosted hand card".to_string(),
            kind: CardKind::Spell,
            cost: 9,
            abilities: vec![Ability::new(
                Trigger::spellboosted(),
                Effect::Damage(Target::EnemyLeader, 3.into()),
            )],
            ..Default::default()
        });
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        let me = player_mut(&mut game, Seat::First);
        me.max_pp = 10;
        me.pp = 10;
        me.hand = vec![make_hand_card(500, 930), make_hand_card(501, 931)];

        game.step(&db, Action::Play { hand: 0 }).unwrap();

        assert!(
            game.player(Seat::First)
                .deck
                .iter()
                .any(|h| h.card() == CardId::new(931)),
            "the boosted card is in the deck"
        );
        assert_eq!(
            game.player(Seat::Second).life,
            17,
            "the spellboosted ability works from the deck"
        );
    }

    /// 【スペルブースト時】は、積んだ後に手札を離れて場に出たカードでは働かない [rule:in-hand.held-at-resolve]。
    #[test]
    fn a_spellboosted_ability_does_not_work_after_the_card_leaves_the_hand() {
        let mut db = db();
        db.insert(CardDef {
            id: CardId::new(940),
            name: "put from hand".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![
                Ability::new(Trigger::Spell, Effect::PutFromHand(0))
                    .choose(ChoiceFilter::AllyHandCard, 1),
            ],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(941),
            name: "spellboosted follower".to_string(),
            kind: CardKind::Follower,
            cost: 2,
            atk: 2,
            life: 2,
            abilities: vec![Ability::new(
                Trigger::spellboosted(),
                Effect::Damage(Target::EnemyLeader, 3.into()),
            )],
            ..Default::default()
        });
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        let me = player_mut(&mut game, Seat::First);
        me.max_pp = 10;
        me.pp = 10;
        me.hand = vec![make_hand_card(500, 940), make_hand_card(501, 941)];

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        game.step(&db, Action::Choose(Pick::Hand(0))).unwrap();

        assert!(
            game.player(Seat::First)
                .board
                .iter()
                .any(|u| u.card == CardId::new(941)),
            "the boosted card went to the board"
        );
        assert_eq!(
            game.player(Seat::Second).life,
            20,
            "the card left the hand and the deck, so the spellboosted ability does not work"
        );
    }
}
