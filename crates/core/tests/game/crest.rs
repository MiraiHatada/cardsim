//! クレストとリーダーエリア [rule:crest.leader-area-limit] ほか。

mod slots {
    use cardsim_core::{CardId, Crest, Faith, InstanceId, LeaderArea};

    /// クレストと【信仰】は5つの枠を共有する [rule:crest.shared-slots]。4つでは埋まらず、5つで埋まる [rule:crest.leader-area-limit]。
    #[test]
    fn five_slots_are_shared_between_crests_and_faiths() {
        let crest = |id: u32| Crest {
            id: InstanceId(id),
            card: CardId::new(900),
            countdown: None,
            once_used: false,
            options_used: 0,
        };
        let faith = || Faith {
            source: CardId::new(901),
            value: 0,
            granted: Vec::new(),
        };

        let mut area = LeaderArea {
            faiths: vec![faith()],
            crests: vec![crest(1), crest(2), crest(3)],
        };
        assert_eq!(area.len(), 4);
        assert!(!area.is_full());

        area.crests.push(crest(4));
        assert_eq!(area.len(), 5);
        assert!(area.is_full());
    }
}

mod rulings {
    use crate::cards::rulings::*;
    use cardsim_core::effect::Target;

    use cardsim_core::{
        Ability, Action, CardDef, CardId, CardKind, ChoiceFilter, Effect, Seat, Trigger,
    };

    /// 「自分のターンごとに1回」は持ち主のターンの間だけ働く [rule:crest.once-per-own-turn]。
    #[test]
    fn once_per_own_turn_works_only_on_the_holders_turn() {
        let db = faq_db();
        let mut g = setup(&db, &[HEAL_ENEMY]);
        player_mut(&mut g, Seat::Second)
            .leader_area
            .crests
            .push(crest_of(50, CREST_HEAL_PING));
        play(&mut g, &db, 0);
        assert_eq!(g.player(Seat::Second).life, 20);
        g.step(&db, Action::EndTurn).unwrap();
        let opp = player_mut(&mut g, Seat::Second);
        opp.hand = vec![make_hand_card(950, HEAL_OWN), make_hand_card(951, HEAL_OWN)];
        opp.pp = 10;
        opp.life = 15;
        play(&mut g, &db, 0);
        play(&mut g, &db, 0);
        // 1回目のプレイでは+1して-1、2回目のプレイでは+1だけでダメージは無い。
        assert_eq!(g.player(Seat::Second).life, 16);
    }

    /// リーダーエリアが埋まっていると新しいクレストは得られず、カードの残りの効果は働く [rule:crest.full]。
    #[test]
    fn a_full_leader_area_takes_no_new_crest() {
        let db = faq_db();
        for (crests, faiths) in [(5, 0), (4, 1)] {
            let mut g = setup(&db, &[GAIN_CREST_DRAW]);
            fill_leader_area(&mut g, crests, faiths);
            let hand = g.player(Seat::First).hand.len();
            play(&mut g, &db, 0);
            let me = g.player(Seat::First);
            assert_eq!(
                me.leader_area.crests.len(),
                crests as usize,
                "{crests} crests, {faiths} faiths"
            );
            assert!(
                !me.leader_area
                    .crests
                    .iter()
                    .any(|c| c.card == CardId::new(PLAIN_CREST))
            );
            assert_eq!(me.hand.len(), hand, "the draw still works");
        }
    }

    #[test]
    fn four_slots_used_leave_room_for_one_crest() {
        let db = faq_db();
        for (crests, faiths) in [(4, 0), (3, 1)] {
            let mut g = setup(&db, &[GAIN_CREST_DRAW]);
            fill_leader_area(&mut g, crests, faiths);
            play(&mut g, &db, 0);
            let me = g.player(Seat::First);
            assert_eq!(me.leader_area.crests.len(), crests as usize + 1);
            assert_eq!(
                me.leader_area.crests.last().unwrap().card,
                CardId::new(PLAIN_CREST)
            );
        }
    }

    /// クレストは場のカードではないので、場のカードを選ぶ効果の対象にならない [rule:crest.definition]。
    #[test]
    fn a_crest_is_not_a_target_of_a_board_card_choice() {
        let mut db = faq_db();
        db.insert(CardDef {
            id: CardId::new(470),
            name: "board card spell".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![
                Ability::new(Trigger::Spell, Effect::Banish(Target::Chosen(0)))
                    .choose(ChoiceFilter::BoardCard, 1),
            ],
            ..Default::default()
        });
        let mut g = setup(&db, &[]);
        player_mut(&mut g, Seat::Second)
            .leader_area
            .crests
            .push(crest_of(50, PLAIN_CREST));
        let me = player_mut(&mut g, Seat::First);
        me.hand.push(make_hand_card(970, 470));
        let hand = me.hand.len() - 1;
        assert!(
            !g.legal_actions(&db).contains(&Action::Play { hand }),
            "the only card outside the hand is a crest, which is not a board card"
        );
    }
}

mod effect_steps {
    use crate::cards::effect_steps::*;

    use cardsim_core::{Action, CardId, Seat};

    #[test]
    fn every_crest_countdown_goes_up_by_one() {
        // (card:90064310): 自分のクレストのカウントをすべて1増やす。
        let db = effect_steps_db();
        let mut g = start(&db, &[DESPAIR, 1, 2, 3]);
        enemy_unit(&mut g, 60, 11, 3, 3);
        player_mut(&mut g, Seat::First)
            .leader_area
            .crests
            .push(cardsim_core::Crest {
                id: test_id(900),
                card: CardId::new(LILY),
                countdown: Some(1),
                once_used: false,
                options_used: 0,
            });
        // カウントを持たない（永続の）クレストは変わらない。
        player_mut(&mut g, Seat::First)
            .leader_area
            .crests
            .push(cardsim_core::Crest {
                id: test_id(901),
                card: CardId::new(HIMEKA),
                countdown: None,
                once_used: false,
                options_used: 0,
            });
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        let me = g.player(Seat::First);
        assert_eq!(me.leader_area.crests[0].countdown, Some(2), "1 + 1");
        assert_eq!(
            me.leader_area.crests[1].countdown, None,
            "a permanent crest is unchanged"
        );
    }
}

mod countdown_stage {
    use crate::cards::rulings::*;

    use cardsim_core::{Action, CardKind, Keywords, Seat, ViewEvent};

    /// クレストのカウントダウンはクレストの段で進む。
    /// 0になったクレストの【ラストワード】は場のカードの「自分のターン開始時」より後に働く [rule:crest.countdown-stage] [rule:turn-start.order] [rule:turn-start.direct-summon]。
    #[test]
    fn a_crest_last_word_works_after_the_board_turn_start() {
        let db = faq_db();
        let mut g = setup(&db, &[]);
        let me = player_mut(&mut g, Seat::First);
        let mut last_word = crest_of(50, CREST_LAST_WORD_HEAL_ONE);
        last_word.countdown = Some(1);
        me.leader_area.crests.push(last_word);
        me.board = vec![unit(60, START_PING_IF_HURT, 1, 1)];
        me.life = 19;
        g.step(&db, Action::EndTurn).unwrap();
        let moments = g
            .step_recording(&db, Action::EndTurn)
            .expect("the turn ends");
        let fired = moments
            .iter()
            .find(|moment| {
                matches!(
                    moment.event,
                    ViewEvent::AbilityFired { seat: Seat::First, card, .. }
                        if card.raw() == CREST_LAST_WORD_HEAL_ONE
                )
            })
            .expect("the lost crest's last word works");
        let ViewEvent::AbilityFired { source, card, .. } = fired.event else {
            unreachable!("the moment is the ability found above");
        };
        assert_eq!(source, None, "a lost crest has no hidden instance");
        assert_eq!(
            card.raw(),
            CREST_LAST_WORD_HEAL_ONE,
            "the crest is named by its card"
        );
        let me = g.player(Seat::First);
        assert!(
            me.leader_area.crests.is_empty(),
            "countdown 0 loses the crest"
        );
        assert_eq!(
            me.life, 20,
            "the last word heals after the board turn start"
        );
        assert_eq!(
            g.player(Seat::Second).life,
            19,
            "the board turn-start condition saw the lower life"
        );
    }

    /// カウントダウンが0になったクレストは失われるが、クレストは場のカードではないので墓場が増えない [rule:crest.countdown] [rule:crest.destroyed-no-graveyard]。
    #[test]
    fn a_crest_lost_by_countdown_does_not_fill_the_cemetery() {
        let db = faq_db();
        let mut g = setup(&db, &[]);
        let me = player_mut(&mut g, Seat::First);
        let mut last_word = crest_of(50, CREST_LAST_WORD_HEAL_ONE);
        last_word.countdown = Some(1);
        me.leader_area.crests.push(last_word);
        me.life = 19;
        let cemetery = me.cemetery;
        g.step(&db, Action::EndTurn).unwrap();
        g.step(&db, Action::EndTurn).unwrap();
        let me = g.player(Seat::First);
        assert!(
            me.leader_area.crests.is_empty(),
            "countdown 0 loses the crest"
        );
        assert_eq!(me.life, 20, "its last word still works");
        assert_eq!(me.cemetery, cemetery);
        assert_eq!(
            me.cards_sent_to_cemetery, 0,
            "the crest is not a card in a zone"
        );
    }

    /// カウントダウンが0になるターンにも、そのクレストの「自分のターン開始時」は働く [rule:crest.countdown-last-turn]。
    #[test]
    fn a_crest_turn_start_works_on_the_turn_its_countdown_reaches_zero() {
        let db = faq_db();
        let mut g = setup(&db, &[]);
        let me = player_mut(&mut g, Seat::First);
        let mut crest = crest_of(50, CREST_START_PING_ONE);
        crest.countdown = Some(1);
        me.leader_area.crests.push(crest);
        g.step(&db, Action::EndTurn).unwrap();
        g.step(&db, Action::EndTurn).unwrap();
        assert!(
            g.player(Seat::First).leader_area.crests.is_empty(),
            "countdown 0 loses the crest"
        );
        assert_eq!(
            g.player(Seat::Second).life,
            19,
            "the turn-start ability works on the last turn"
        );
    }

    /// 《FAQ:agsrdqy6lk4n》：クレストの「自分のターン開始時」は、カウントダウン1のアミュレットが割れるより先に働く [rule:turn-start.order] [rule:turn-start.crests-first]。
    /// クレストの+1を受けた手札のカードだけコストが1上がり、【ラストワード】で引いた2枚は上がらない。
    #[test]
    fn the_crest_turn_start_runs_before_an_amulet_breaks() {
        let db = faq_db();
        let mut g = setup(&db, &[ATTACK_KILL]);
        let me = player_mut(&mut g, Seat::First);
        me.leader_area.crests.push(crest_of(50, CREST_RAISE_HAND));
        let mut church = make_unit(
            60,
            AMULET_LW_DRAW_TWO,
            CardKind::Amulet,
            0,
            0,
            Keywords::NONE,
            0,
        );
        church.countdown = Some(1);
        me.board = vec![church];

        // 1回目で先攻のターンが終わり、2回目で先攻の次のターン開始になる。
        g.step(&db, Action::EndTurn).unwrap();
        let moments = g.step_recording(&db, Action::EndTurn).unwrap();
        let steps: Vec<String> = moments
            .iter()
            .filter_map(|m| match m.event {
                ViewEvent::AbilityFired { card, .. } => Some(format!("fired {}", card.raw())),
                ViewEvent::Destroyed { card, .. } => Some(format!("destroyed {}", card.raw())),
                _ => None,
            })
            .collect();
        assert_eq!(
            steps,
            vec![
                format!("fired {CREST_RAISE_HAND}"),
                format!("destroyed {AMULET_LW_DRAW_TWO}"),
                format!("fired {AMULET_LW_DRAW_TWO}"),
            ],
            "the crest works before the countdown breaks the amulet"
        );
        let me = g.player(Seat::First);
        assert_eq!(
            me.hand.len(),
            4,
            "the last word drew 2 and the turn-start rule drew 1"
        );
        assert_eq!(
            me.hand[0].state.temp_cost_mod, 1,
            "the crest raised the cost of the card in hand"
        );
        for card in &me.hand[1..] {
            assert_eq!(
                card.state.temp_cost_mod, 0,
                "the cards drawn by the last word were not raised"
            );
        }
    }
}

mod banished_trigger {
    use crate::cards::rulings::*;
    use cardsim_core::effect::Target;
    use cardsim_core::{
        Ability, Action, CardDb, CardDef, CardId, CardKind, Effect, Seat, Trigger, ViewEvent,
    };

    const TRIGGER_CREST: u32 = 700;
    const BANISH_CRESTS: u32 = 701;
    const DESTROY_CREST: u32 = 702;
    const SELF_DESTROY_CREST: u32 = 703;

    /// 「場で消滅したとき」にリーダーを2回復するクレストを入れたDB。
    fn crest_db() -> CardDb {
        let mut db = faq_db();
        db.insert(CardDef {
            id: CardId::new(TRIGGER_CREST),
            name: "crest with a banished trigger".to_string(),
            kind: CardKind::Crest,
            abilities: vec![Ability::new(
                Trigger::BanishedFromField,
                Effect::Heal(Target::OwnLeader, 2.into()),
            )],
            ..Default::default()
        });
        db
    }

    fn spell(id: u32, name: &str, effect: Effect) -> CardDef {
        CardDef {
            id: CardId::new(id),
            name: name.to_string(),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![Ability::new(Trigger::Spell, effect)],
            ..Default::default()
        }
    }

    // リーダーエリアのクレストは場のカードではない。
    // そのため、消滅しても「場で消滅したとき」は働かず、墓場も増えない [rule:crest.banish-all] [rule:crest.destroyed-no-graveyard] [rule:leave.banished-trigger]。
    #[test]
    fn banishing_a_crest_does_not_work_the_banished_trigger() {
        let mut db = crest_db();
        db.insert(spell(
            BANISH_CRESTS,
            "banish all crests",
            Effect::BanishAllCrests,
        ));
        let mut g = setup(&db, &[BANISH_CRESTS]);
        let me = player_mut(&mut g, Seat::First);
        me.life = 18;
        me.leader_area.crests.push(crest_of(50, TRIGGER_CREST));
        let cemetery = me.cemetery;

        let moments = g
            .step_recording(&db, Action::Play { hand: 0 })
            .expect("play");
        let me = g.player(Seat::First);
        assert!(me.leader_area.crests.is_empty());
        assert_eq!(
            me.life, 18,
            "a crest in the leader area is not on the field"
        );
        assert_eq!(
            me.cemetery,
            cemetery + 1,
            "only the spell is in the cemetery"
        );
        assert!(
            moments.iter().any(|moment| matches!(
                moment.event,
                ViewEvent::PutInCemetery { seat: Seat::First, card } if card == CardId::new(BANISH_CRESTS)
            )),
            "the played spell is the card in the cemetery"
        );
    }

    // 効果で破壊したクレスト（(card:10532110) の「自分のクレストを破壊」）でも墓場は増えない [rule:crest.destroy-by-effect] [rule:crest.destroyed-no-graveyard]。
    // クレストはリーダーエリアにあるため。
    #[test]
    fn destroying_a_crest_by_effect_does_not_fill_the_cemetery() {
        let mut db = crest_db();
        db.insert(spell(
            DESTROY_CREST,
            "destroy own crest",
            Effect::DestroyOwnCrest(CardId::new(TRIGGER_CREST)),
        ));
        let mut g = setup(&db, &[DESTROY_CREST]);
        let me = player_mut(&mut g, Seat::First);
        me.life = 18;
        me.leader_area.crests.push(crest_of(50, TRIGGER_CREST));
        let cemetery = me.cemetery;

        let moments = g
            .step_recording(&db, Action::Play { hand: 0 })
            .expect("play");
        let me = g.player(Seat::First);
        assert!(me.leader_area.crests.is_empty());
        assert_eq!(me.life, 18, "the crest is not a field card");
        assert_eq!(
            me.cemetery,
            cemetery + 1,
            "only the spell is in the cemetery"
        );
        assert!(
            moments.iter().any(|moment| matches!(
                moment.event,
                ViewEvent::PutInCemetery { seat: Seat::First, card } if card == CardId::new(DESTROY_CREST)
            )),
            "the played spell is the card in the cemetery"
        );
    }

    // クレスト自身の「これを破壊」も、リーダーエリアから取り除く [rule:crest.destroyed-no-graveyard]。
    // 場のカードではないので墓場は増えず、【ラストワード】は働く [rule:crest.destroy-by-effect]。
    #[test]
    fn a_crest_that_destroys_itself_leaves_the_leader_area() {
        let mut db = crest_db();
        db.insert(CardDef {
            id: CardId::new(SELF_DESTROY_CREST),
            name: "crest that destroys itself".to_string(),
            kind: CardKind::Crest,
            abilities: vec![
                Ability::new(Trigger::OwnTurnEnd, Effect::Destroy(Target::This)),
                Ability::new(
                    Trigger::LastWords,
                    Effect::Heal(Target::OwnLeader, 1.into()),
                ),
            ],
            ..Default::default()
        });
        let mut g = setup(&db, &[]);
        let me = player_mut(&mut g, Seat::First);
        me.life = 18;
        me.leader_area.crests.push(crest_of(50, SELF_DESTROY_CREST));
        let cemetery = me.cemetery;

        g.step(&db, Action::EndTurn).unwrap();

        let me = g.player(Seat::First);
        assert!(
            me.leader_area.crests.is_empty(),
            "the crest destroys itself"
        );
        assert_eq!(me.life, 19, "its last word works");
        assert_eq!(me.cemetery, cemetery, "a crest is not a field card");
        assert_eq!(
            me.cards_sent_to_cemetery, 0,
            "the crest is not counted as a card sent to the cemetery"
        );
    }
}

mod sequential_options {
    use crate::common::*;
    use cardsim_core::effect::Target;
    use cardsim_core::{
        Ability, Action, CardDb, CardDef, CardId, CardKind, Crest, Effect, Seat, Trigger,
    };

    const SEQUENTIAL: u32 = 501;
    const START_SEQUENTIAL: u32 = 502;

    fn test_db() -> CardDb {
        let mut db = crate::common::db();
        db.insert(CardDef {
            id: CardId::new(SEQUENTIAL),
            name: "sequential crest".to_string(),
            kind: CardKind::Crest,
            cost: 0,
            abilities: vec![Ability::new(
                Trigger::OwnTurnEnd,
                Effect::InTurn(vec![
                    Effect::Damage(Target::EnemyLeader, 1.into()),
                    Effect::Damage(Target::EnemyLeader, 2.into()),
                ]),
            )],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(START_SEQUENTIAL),
            name: "start sequential crest".to_string(),
            kind: CardKind::Crest,
            cost: 0,
            abilities: vec![Ability::new(
                Trigger::OwnTurnStart,
                Effect::InTurn(vec![
                    Effect::Damage(Target::EnemyLeader, 1.into()),
                    Effect::Damage(Target::EnemyLeader, 2.into()),
                ]),
            )],
            ..Default::default()
        });
        db
    }

    /// クレストの「下記の能力から順に1つ」は、働いた選択肢のビットをクレストに持ち、次の番号へ進む。
    #[test]
    fn a_crest_runs_its_options_in_order_across_turns() {
        let db = test_db();
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        player_mut(&mut game, Seat::First)
            .leader_area
            .crests
            .push(Crest {
                id: test_id(1),
                card: CardId::new(SEQUENTIAL),
                countdown: None,
                once_used: false,
                options_used: 0,
            });
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(game.player(Seat::Second).life, 19, "the first option");
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(
            game.player(Seat::Second).life,
            19,
            "the opponent's turn end"
        );
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(game.player(Seat::Second).life, 17, "the second option");
        // 使い切った後にもう一度働いても、無い番号のビットは立てず、`options_used` は変わらない。
        game.step(&db, Action::EndTurn).unwrap();
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(game.player(Seat::Second).life, 17, "no third option");
        assert_eq!(
            game.player(Seat::First).leader_area.crests[0].options_used,
            0b11
        );
    }

    /// ターン開始時のカウントダウンで0になって失われるターンにも、その開始時の能力は働く [rule:crest.countdown-last-turn]。
    /// `InTurn` は積んだ時点のビットから次の選択肢を選ぶ。
    #[test]
    fn a_crest_lost_at_turn_start_still_runs_the_next_option() {
        let db = test_db();
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        player_mut(&mut game, Seat::First)
            .leader_area
            .crests
            .push(Crest {
                id: test_id(2),
                card: CardId::new(START_SEQUENTIAL),
                countdown: Some(2),
                once_used: false,
                options_used: 0,
            });
        // 1回目の自分のターン開始時：カウント2 → 1、選択肢（1）の1ダメージ。
        game.step(&db, Action::EndTurn).unwrap();
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(game.player(Seat::Second).life, 19, "the first option");
        // 2回目の自分のターン開始時：カウント1 → 0でクレストを失う。積んだ時点の `options_used` が1なので、選択肢（2）の2ダメージが働く。
        game.step(&db, Action::EndTurn).unwrap();
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(game.player(Seat::Second).life, 17, "the second option");
        assert!(game.player(Seat::First).leader_area.crests.is_empty());
    }
}
