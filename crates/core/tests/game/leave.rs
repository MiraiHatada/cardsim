//! 場を離れる・消滅 [rule:leave.scope] ほか。

mod primitives {
    use crate::cards::primitives::*;
    use cardsim_core::effect::Target;
    use cardsim_core::{
        Ability, Action, CardDef, CardId, CardKind, ChoiceFilter, Effect, Evolution, Keywords,
        Pick, Seat, Trigger,
    };

    // 効果で直接破壊したカードは破壊されたカードの記録に入り、消滅させたカードは入らない [rule:count.destroyed-scope]。
    #[test]
    fn destroy_fires_last_words_banish_does_not() {
        for (effect, last_words) in [
            (Effect::Destroy(Target::Chosen(0)), true),
            (Effect::Banish(Target::Chosen(0)), false),
        ] {
            let db = spell_db(effect, Some(ChoiceFilter::EnemyFollower));
            let mut g = setup(&db, 3);
            enemy(&mut g, &[(500, LW_FOLLOWER, 9, Keywords::NONE)]);
            let hand_before = g.player(Seat::Second).hand.len();
            cast(&mut g, &db);
            g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
            let op = g.player(Seat::Second);
            assert!(op.board.is_empty());
            assert_eq!(
                op.tally
                    .destroyed_followers
                    .contains(&CardId::new(LW_FOLLOWER)),
                last_words,
                "only the destroyed follower is recorded"
            );
            assert_eq!(op.cemetery, u32::from(last_words));
            assert_eq!(op.banished.contains(&CardId::new(LW_FOLLOWER)), !last_words);
            assert_eq!(op.hand.len(), hand_before + usize::from(last_words));
        }
    }

    /// 手札から捨てたカードは破壊されたカードの記録に入らない [rule:count.destroyed-scope]。
    #[test]
    fn discarding_a_follower_does_not_record_it_as_destroyed() {
        let db = spell_db(Effect::DiscardHand, None);
        let mut g = setup(&db, 3);
        player_mut(&mut g, Seat::First)
            .hand
            .push(make_hand_card(901, 1));
        cast(&mut g, &db);
        let me = g.player(Seat::First);
        assert!(me.hand.is_empty(), "the follower was discarded");
        assert!(
            me.tally.destroyed_followers.is_empty(),
            "a discarded card is not recorded as destroyed"
        );
    }

    /// 破壊されたフォロワーの記録にはトークンも入り、破壊されたフォロワーを参照する再召喚の候補になる [rule:count.destroyed-tokens]。
    #[test]
    fn a_destroyed_token_is_recorded_and_reanimated() {
        const TOKEN: u32 = 90071110;
        let mut db = spell_db(
            Effect::Seq(vec![
                Effect::Destroy(Target::AllyFollowers),
                Effect::Reanimate(4),
            ]),
            None,
        );
        db.insert(CardDef {
            id: CardId::new(TOKEN),
            name: "token follower 1/1".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            ..Default::default()
        });
        let mut g = setup(&db, 3);
        player_mut(&mut g, Seat::First).board = vec![make_unit(
            500,
            TOKEN,
            CardKind::Follower,
            1,
            1,
            Keywords::NONE,
            0,
        )];
        cast(&mut g, &db);
        let me = g.player(Seat::First);
        assert_eq!(
            me.tally.destroyed_followers,
            vec![CardId::new(TOKEN)],
            "the destroyed token is recorded"
        );
        assert_eq!(
            me.board.iter().map(|u| u.card).collect::<Vec<_>>(),
            vec![CardId::new(TOKEN)],
            "the token is a reanimate candidate"
        );
    }

    /// 超進化は自分のターン中、能力による破壊を防ぐ [rule:evolve.super-indestructible] [rule:evolve.super-bonus]。
    /// 消滅は防がない [rule:leave.banish-vs-super]。
    #[test]
    fn banishing_a_super_evolved_follower_removes_it_but_destroying_does_not() {
        for (effect, removed) in [
            (Effect::Destroy(Target::Chosen(0)), false),
            (Effect::Banish(Target::Chosen(0)), true),
        ] {
            let db = spell_db(effect, Some(ChoiceFilter::AllyFollower));
            let mut g = setup(&db, 4);
            let me = player_mut(&mut g, Seat::First);
            me.board = vec![make_unit(
                500,
                LW_FOLLOWER,
                CardKind::Follower,
                2,
                2,
                Keywords::NONE,
                0,
            )];
            player_mut(&mut g, Seat::First).board[0].evolution = Evolution::SuperEvolved;
            cast(&mut g, &db);
            g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
            assert_eq!(g.player(Seat::First).board.is_empty(), removed);
        }
    }

    /// アミュレットをまとめて消滅させる効果でも、ラストワードは働かない [rule:leave.banish-amulets]。
    #[test]
    fn banishing_all_amulets_does_not_fire_their_last_words() {
        let mut db = spell_db(Effect::Banish(Target::AllAmulets), None);
        db.insert(CardDef {
            id: CardId::new(103),
            name: "amulet last words: draw 1".to_string(),
            kind: CardKind::Amulet,
            cost: 1,
            abilities: vec![Ability::new(Trigger::last_words(), Effect::Draw(1.into()))],
            ..Default::default()
        });
        let mut g = setup(&db, 5);
        let me = player_mut(&mut g, Seat::First);
        me.board = vec![make_unit(
            500,
            103,
            CardKind::Amulet,
            0,
            0,
            Keywords::NONE,
            0,
        )];
        let hand_before = g.player(Seat::First).hand.len();
        let cemetery_before = g.player(Seat::First).cemetery;
        cast(&mut g, &db);
        let me = g.player(Seat::First);
        assert!(me.board.is_empty());
        assert_eq!(
            me.cemetery,
            cemetery_before + 1,
            "only the played spell fills the cemetery"
        );
        assert_eq!(me.hand.len(), hand_before - 1, "last words did not run");
        assert_eq!(me.banished, vec![CardId::new(103)]);
    }
}

mod watchers {
    use crate::cards::watchers::*;
    use cardsim_core::effect::Target;
    use cardsim_core::{
        Ability, Action, CardDef, CardId, CardKind, ChoiceFilter, Effect, Keywords, Pick, Seat,
        Trigger,
    };

    // ----- 自分のフォロワーが場から去るたび -----------------------------

    /// 自分のフォロワーが場を離れると、破壊でも手札の「場を離れたとき」の能力が働く [rule:leave.ally-left-each]。
    #[test]
    fn a_destroyed_follower_lowers_the_cost_of_the_hand_card() {
        let db = watchers_db();
        let mut g = start(&db, &[BALE, PING_ALLY, 1, 2]);
        add_unit(&mut g, Seat::First, 50, 1, 1, 1);
        assert_eq!(cost_in_hand(&g, &db, Seat::First, BALE), 8);
        g.step(&db, Action::Play { hand: 1 }).expect("damage it");
        assert!(g.player(Seat::First).board.is_empty());
        assert_eq!(
            cost_in_hand(&g, &db, Seat::First, BALE),
            7,
            "it left the board, so -1 (destruction leaves too)"
        );
    }

    /// フォロワーが場から手札に戻ったときも、場を離れたとみなす [rule:leave.ally-left-each]。
    #[test]
    fn a_follower_returned_to_the_hand_also_counts() {
        let db = watchers_db();
        let mut g = start(&db, &[BALE, 1, 2, 3]);
        add_unit(&mut g, Seat::First, 50, 2, 2, 2);
        // 手札に戻す：自分の場のカードを1枚選ぶ。
        let bounce = Effect::ReturnToHand(Target::Chosen(0));
        let mut db2 = db.clone();
        db2.insert(CardDef {
            id: CardId::new(820),
            name: "bounce".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![Ability::new(Trigger::Spell, bounce).choose(ChoiceFilter::AllyCard, 1)],
            ..Default::default()
        });
        player_mut(&mut g, Seat::First)
            .hand
            .push(make_hand_card(300, 820));
        g.step(&db2, Action::Play { hand: 4 }).expect("play");
        g.step(&db2, Action::Choose(Pick::Ally(0))).expect("choose");
        assert_eq!(
            cost_in_hand(&g, &db2, Seat::First, BALE),
            7,
            "returning to the hand also leaves the board"
        );
    }

    /// 場で変身したカードは場を離れたとは扱わない [rule:transform.not-leave]。
    #[test]
    fn a_transformation_does_not_count_as_leaving_the_board() {
        let db = watchers_db();
        let mut g = start(&db, &[BALE, 1, 2, 3]);
        add_unit(&mut g, Seat::First, 50, 2, 2, 2);
        let mut db2 = db.clone();
        db2.insert(CardDef {
            id: CardId::new(821),
            name: "transform".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![
                Ability::new(
                    Trigger::Spell,
                    Effect::Transform(Target::Chosen(0), CardId::new(1)),
                )
                .choose(ChoiceFilter::AllyFollower, 1),
            ],
            ..Default::default()
        });
        player_mut(&mut g, Seat::First)
            .hand
            .push(make_hand_card(300, 821));
        g.step(&db2, Action::Play { hand: 4 }).expect("play");
        g.step(&db2, Action::Choose(Pick::Ally(0))).expect("choose");
        assert_eq!(
            cost_in_hand(&g, &db2, Seat::First, BALE),
            8,
            "a transformation does not leave the board"
        );
    }

    /// 同時に離れた枚数だけ働き、消滅でも働く [rule:leave.ally-left-each]。
    #[test]
    fn simultaneous_leaves_and_banish_each_count() {
        let db = watchers_db();
        // 5体が同時に破壊され、手札のコストは8から3になる。
        let mut g = start(&db, &[BALE, PING_ALLY, 1, 2]);
        for i in 0..5 {
            add_unit(&mut g, Seat::First, 50 + i, 1, 1, 1);
        }
        assert_eq!(cost_in_hand(&g, &db, Seat::First, BALE), 8);
        g.step(&db, Action::Play { hand: 1 })
            .expect("damage all followers");
        assert!(g.player(Seat::First).board.is_empty());
        assert_eq!(
            cost_in_hand(&g, &db, Seat::First, BALE),
            3,
            "five simultaneous leaves lower it by five"
        );

        // 1体の消滅でコストは8から7になる。
        let mut g = start(&db, &[BALE, 1, 2, 3]);
        add_unit(&mut g, Seat::First, 60, 2, 2, 2);
        let mut db2 = db.clone();
        db2.insert(CardDef {
            id: CardId::new(822),
            name: "banish ally".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![
                Ability::new(Trigger::Spell, Effect::Banish(Target::Chosen(0)))
                    .choose(ChoiceFilter::AllyFollower, 1),
            ],
            ..Default::default()
        });
        player_mut(&mut g, Seat::First)
            .hand
            .push(make_hand_card(300, 822));
        g.step(&db2, Action::Play { hand: 4 }).expect("play");
        g.step(&db2, Action::Choose(Pick::Ally(0))).expect("choose");
        assert_eq!(
            cost_in_hand(&g, &db2, Seat::First, BALE),
            7,
            "banishing also leaves the board"
        );
    }

    // ----- 自分の【守護】フォロワーが破壊されるたび ---------------------

    #[test]
    fn a_destroyed_ward_follower_grows_the_watcher() {
        let db = watchers_db();
        let mut g = start(&db, &[KILL_WARD, 1, 2, 3]);
        add_unit(&mut g, Seat::First, 50, SALISSA, 2, 2);
        let ward = make_unit(51, 3, CardKind::Follower, 3, 3, Keywords::WARD, 0);
        player_mut(&mut g, Seat::First).board.push(ward);
        g.step(&db, Action::Play { hand: 0 })
            .expect("destroy the ward");
        let salissa = &g.player(Seat::First).board[0];
        assert_eq!(salissa.card, CardId::new(SALISSA));
        assert_eq!((salissa.atk, salissa.life), (3, 3), "destroyed, so +1/+1");
    }

    #[test]
    fn a_destroyed_follower_without_the_keyword_does_not() {
        let db = watchers_db();
        let mut g = start(&db, &[KILL_WARD, 1, 2, 3]);
        add_unit(&mut g, Seat::First, 50, SALISSA, 2, 2);
        add_unit(&mut g, Seat::First, 51, 2, 2, 2);
        // 守護のフォロワーがいないので、`KILL_WARD` は何もしない（候補が無くてもプレイできる）。
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        let salissa = &g.player(Seat::First).board[0];
        assert_eq!((salissa.atk, salissa.life), (2, 2));
    }
}

mod simultaneous {
    use crate::cards::rulings::*;

    use cardsim_core::Seat;

    /// 2枠を1段で破壊すると同時の破壊になり、ターンプレイヤーの側のラストワードが先に働く [rule:lastword.destroyed-order]。
    #[test]
    fn destroying_two_choices_in_one_step_is_simultaneous() {
        let mut db = faq_db();
        db.insert(cardsim_core::CardDef {
            id: cardsim_core::CardId::new(WIPE_FOLLOWERS),
            name: "two choices".to_string(),
            kind: cardsim_core::CardKind::Spell,
            cost: 1,
            abilities: vec![
                cardsim_core::Ability::new(
                    cardsim_core::Trigger::Spell,
                    cardsim_core::Effect::Destroy(cardsim_core::effect::Target::AllChosen),
                )
                .choose(cardsim_core::ChoiceFilter::AllyFollower, 1)
                .choose(cardsim_core::ChoiceFilter::EnemyFollower, 1),
            ],
            ..Default::default()
        });
        let mut g = setup(&db, &[WIPE_FOLLOWERS]);
        player_mut(&mut g, Seat::First).board = vec![unit(10, LW_PING_ENEMY, 1, 1)];
        player_mut(&mut g, Seat::Second).board = vec![unit(20, LW_HEAL_OWN, 1, 1)];
        g.step(&db, cardsim_core::Action::Play { hand: 0 }).unwrap();
        g.step(
            &db,
            cardsim_core::Action::Choose(cardsim_core::Pick::Ally(0)),
        )
        .unwrap();
        g.step(
            &db,
            cardsim_core::Action::Choose(cardsim_core::Pick::Enemy(0)),
        )
        .unwrap();
        assert!(g.player(Seat::First).board.is_empty());
        assert!(g.player(Seat::Second).board.is_empty());
        assert_eq!(
            g.player(Seat::Second).life,
            20,
            "the turn player's ping lands before the opponent's heal"
        );
    }
    /// 両陣営のフォロワーが1つの段で同時に破壊されたとき、ラストワードはターンプレイヤー側から働く。
    /// 相手のリーダーを削る自分のラストワードが、相手のリーダーを回復する相手のラストワードより先 [rule:lastword.destroyed-order]。
    #[test]
    fn last_words_of_both_sides_run_turn_player_first() {
        let db = faq_db();
        let mut g = setup(&db, &[WIPE_FOLLOWERS]);
        player_mut(&mut g, Seat::First).board =
            vec![unit(10, LW_PING_ENEMY, 1, 1), unit(11, LW_PING_ENEMY, 1, 1)];
        player_mut(&mut g, Seat::Second).board =
            vec![unit(20, LW_HEAL_OWN, 1, 1), unit(21, LW_HEAL_OWN, 1, 1)];
        play(&mut g, &db, 0);
        assert_eq!(
            g.player(Seat::Second).life,
            20,
            "the turn player's pings land before the opponent's heals"
        );
    }
}

mod banished {
    use crate::cards::watchers::*;
    use cardsim_core::{
        Ability, Action, CardDef, CardId, CardKind, Cond, Effect, Held, InstanceId, Keywords, Pick,
        Seat, Trigger, Value,
    };

    /// 自分のカードが場で消滅すると、見張るカードが消えた枚数だけ働く。
    /// 消滅させるカード自身が消滅したときは、もう場にいないので働かない [rule:leave.banished-watchers]。
    #[test]
    fn banishing_two_amulets_fires_the_watcher_twice_and_never_for_itself() {
        let db = watchers_db();
        let mut g = start(&db, &[]);
        add_unit(&mut g, Seat::First, 50, BANISH_DRAWER, 1, 3);
        add_amulet(&mut g, Seat::First, 51, BANISH_AMULET_WATCHER, 3);
        add_amulet(&mut g, Seat::First, 52, PLAIN_AMULET, 3);
        player_mut(&mut g, Seat::First).hand = vec![make_hand_card(900, BANISH_MY_AMULETS)];

        g.step(&db, Action::Play { hand: 0 }).unwrap();

        let me = g.player(Seat::First);
        assert_eq!(me.board.len(), 1, "only the watcher follower stays");
        assert_eq!(me.board[0].card, CardId::new(BANISH_DRAWER));
        assert_eq!(
            me.hand.len(),
            2,
            "the follower drew one card per banished card"
        );
        assert_eq!(
            me.cemetery, 1,
            "the banished amulet watcher does not work: only the spell is in the cemetery"
        );
    }

    /// 破壊では「場で消滅したとき」は働かない [rule:leave.banished-trigger]。
    #[test]
    fn destroying_does_not_fire_the_banished_watcher() {
        let db = watchers_db();
        let mut g = start(&db, &[]);
        add_unit(&mut g, Seat::First, 50, BANISH_DRAWER, 1, 3);
        add_amulet(&mut g, Seat::First, 51, PLAIN_AMULET, 3);
        player_mut(&mut g, Seat::First).hand = vec![make_hand_card(900, DESTROY_MY_CARD)];

        g.step(&db, Action::Play { hand: 0 }).unwrap();
        g.step(&db, Action::Choose(Pick::Ally(1))).unwrap();

        let me = g.player(Seat::First);
        assert_eq!(me.board.len(), 1, "the watcher stays");
        assert_eq!(
            me.board[0].card,
            CardId::new(BANISH_DRAWER),
            "the destroyed card is the amulet"
        );
        assert_eq!(me.hand.len(), 0, "nothing is drawn");
    }

    /// 同じ消滅で見張るカード自身も場を離れるときは、先に消えた別のカードの分も働かない [rule:leave.banished-watchers-scope]。
    #[test]
    fn a_watcher_does_not_work_when_it_is_banished_with_an_older_card() {
        let db = watchers_db();
        let mut g = start(&db, &[]);
        // 場の古い順：先に消えるアミュレット、そのあとに消える見張るアミュレット。
        add_amulet(&mut g, Seat::First, 51, PLAIN_AMULET, 3);
        add_amulet(&mut g, Seat::First, 52, BANISH_AMULET_WATCHER, 3);
        player_mut(&mut g, Seat::First).hand = vec![make_hand_card(900, BANISH_MY_AMULETS)];

        g.step(&db, Action::Play { hand: 0 }).unwrap();

        let me = g.player(Seat::First);
        assert!(me.board.is_empty(), "both amulets are banished");
        assert_eq!(
            me.cemetery, 1,
            "the watcher is gone when the queued abilities resolve, so only the spell"
        );
    }

    /// 相手の場のフォロワーを消滅させてコピーすると、手札で受けた変化は公開になる [rule:copy.banished] [rule:copy.steal-reveals]。
    #[test]
    fn a_copy_of_a_banished_enemy_follower_reveals_its_hand_state() {
        let db = watchers_db();
        let mut g = start(&db, &[]);
        add_unit(&mut g, Seat::First, 50, BANISH_COPIER, 1, 3);
        let mut enemy = make_unit(70, 11, CardKind::Follower, 5, 5, Keywords::WARD, 0);
        enemy.granted = vec![(CardId::new(GRANTED_TEXT), 0)];
        enemy.hand_granted = 1;
        player_mut(&mut g, Seat::Second).board = vec![enemy];
        player_mut(&mut g, Seat::First).hand = vec![make_hand_card(900, BANISH_ENEMY_CARD)];

        g.step(&db, Action::Play { hand: 0 }).unwrap();
        g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

        let copy = &g
            .player(Seat::First)
            .board
            .iter()
            .find(|u| u.card == CardId::new(11))
            .expect("the banished follower comes back as a copy");
        assert_eq!(copy.hand_granted, 0, "the hand-granted text is public now");
        assert_eq!(
            copy.board_granted(),
            &[(CardId::new(GRANTED_TEXT), 0)],
            "the granted text is in the public part"
        );
        assert_eq!(
            copy.copy_source,
            InstanceId::NONE,
            "the copy does not keep the hidden source"
        );
    }

    /// 奪ったコピーに残る融合の種類の数は、場でまだ働く能力が読む細かさまで [rule:copy.steal-reveals] [fact:screen.card-detail]。
    #[test]
    fn a_stolen_copy_keeps_only_the_fused_kinds_its_live_abilities_read() {
        let asks = |n| Effect::If(Cond::FusedKindsAtLeast(n), Box::new(Effect::Draw(1.into())));
        let counts = || Effect::Draw(Value::FusedKinds);
        let cases = [
            ("nothing reads it", vec![], 0),
            (
                "only a fanfare reads it",
                vec![Ability::new(Trigger::Fanfare, counts())],
                0,
            ),
            (
                "an evolution asks whether it was fused",
                vec![Ability::new(Trigger::SuperEvolve, asks(1))],
                1,
            ),
            (
                "an evolution asks for two kinds",
                vec![Ability::new(Trigger::Evolve, asks(2))],
                3,
            ),
            (
                "an evolution counts the kinds",
                vec![Ability::new(Trigger::SuperEvolve, counts())],
                3,
            ),
            (
                "an evolution works the fanfare again",
                vec![
                    Ability::new(Trigger::Fanfare, counts()),
                    Ability::new(Trigger::SuperEvolve, Effect::ActivateOwnFanfare),
                ],
                3,
            ),
        ];
        for (name, abilities, kept) in cases {
            let mut db = watchers_db();
            db.insert(CardDef {
                abilities,
                ..db.get(CardId::new(11)).clone()
            });
            let mut g = start(&db, &[]);
            add_unit(&mut g, Seat::First, 50, BANISH_COPIER, 1, 3);
            let mut enemy = make_unit(70, 11, CardKind::Follower, 5, 5, Keywords::NONE, 0);
            enemy.fused_kinds = 3;
            // 場に出たときに、印刷の能力の数だけ立つ。
            enemy.held = Held::of(db.get(CardId::new(11)));
            player_mut(&mut g, Seat::Second).board = vec![enemy];
            player_mut(&mut g, Seat::First).hand = vec![make_hand_card(900, BANISH_ENEMY_CARD)];

            g.step(&db, Action::Play { hand: 0 }).unwrap();
            g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

            let board = &g.player(Seat::First).board;
            let copy = board
                .iter()
                .find(|u| u.card == CardId::new(11))
                .expect("the banished follower comes back as a copy");
            assert_eq!(
                (copy.fused_kinds, copy.fused_public),
                (kept, true),
                "{name}"
            );
        }
    }

    /// 場が埋まっているとき、消滅した相手のフォロワーのコピーは出た直後に消滅する [rule:zones.board-overflow-created] [rule:copy.banished]。
    #[test]
    fn a_copy_of_a_banished_follower_is_banished_when_my_board_is_full() {
        let db = watchers_db();
        let mut g = start(&db, &[]);
        add_unit(&mut g, Seat::First, 50, BANISH_COPIER, 1, 3);
        for i in 0..4 {
            add_unit(&mut g, Seat::First, 60 + i, 11, 1, 3);
        }
        player_mut(&mut g, Seat::Second).board = vec![make_unit(
            70,
            11,
            CardKind::Follower,
            5,
            5,
            Keywords::WARD,
            0,
        )];
        player_mut(&mut g, Seat::First).hand = vec![make_hand_card(900, BANISH_ENEMY_CARD)];

        g.step(&db, Action::Play { hand: 0 }).unwrap();
        g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

        let me = g.player(Seat::First);
        assert_eq!(me.board.len(), 5, "no room for the copy");
        assert_eq!(
            me.banished,
            vec![CardId::new(11)],
            "the copy is banished at once"
        );
        assert_eq!(
            me.cards_created, 1,
            "the copy was created and then banished"
        );
    }

    /// 相手のフォロワーが場から消えると、消える直前の状態のコピーが自分の場に出る [rule:copy.banished]。
    #[test]
    fn a_banished_enemy_follower_comes_back_as_its_copy() {
        let db = watchers_db();
        let mut g = start(&db, &[]);
        add_unit(&mut g, Seat::First, 50, BANISH_COPIER, 1, 3);
        let mut enemy = make_unit(70, 11, CardKind::Follower, 5, 5, Keywords::WARD, 0);
        enemy.atk_parts = cardsim_core::Timed::settled(5);
        enemy.refresh_atk();
        enemy.life = 2;
        enemy.max_life = 5;
        player_mut(&mut g, Seat::Second).board = vec![enemy];
        player_mut(&mut g, Seat::First).hand =
            vec![make_hand_card(900, BANISH_ALL_ENEMY_FOLLOWERS)];

        g.step(&db, Action::Play { hand: 0 }).unwrap();

        let me = g.player(Seat::First);
        assert_eq!(me.board.len(), 2, "the copy is on my board");
        let copy = &me.board[1];
        assert_eq!(copy.card, CardId::new(11));
        assert_eq!((copy.atk, copy.life), (5, 2), "the damage is copied");
        assert_eq!(copy.max_life, 5, "the maximum life is copied");
        assert!(
            copy.keywords.contains(Keywords::WARD),
            "keywords are copied"
        );
    }

    /// 相手のフォロワーが場から消滅したときの見張りは、相手のアミュレットが消滅しても働かない。
    #[test]
    fn a_banished_enemy_amulet_is_not_copied() {
        let db = watchers_db();
        let mut g = start(&db, &[]);
        add_unit(&mut g, Seat::First, 50, BANISH_COPIER, 1, 3);
        add_amulet(&mut g, Seat::Second, 71, PLAIN_AMULET, 3);
        player_mut(&mut g, Seat::First).hand = vec![make_hand_card(900, BANISH_ENEMY_CARD)];

        g.step(&db, Action::Play { hand: 0 }).unwrap();
        g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

        let me = g.player(Seat::First);
        assert_eq!(me.board.len(), 1, "no copy of an amulet");
    }

    /// 破壊されて、場を離れるときに消滅する能力で場から消えたフォロワーのコピーも、場に残る。
    /// コピーは新しいカードなので、済んだ破壊の印は写さない [rule:copy.banished]。
    #[test]
    fn a_copy_of_a_destroyed_follower_that_was_banished_stays_on_the_board() {
        let db = watchers_db();
        let mut g = start(&db, &[]);
        add_unit(&mut g, Seat::First, 50, BANISH_COPIER, 1, 3);
        let enemy = make_unit(
            70,
            11,
            CardKind::Follower,
            5,
            5,
            Keywords::BANISH_ON_LEAVE,
            0,
        );
        player_mut(&mut g, Seat::Second).board = vec![enemy];
        player_mut(&mut g, Seat::First).hand = vec![make_hand_card(900, DESTROY_ENEMY_CARD)];

        g.step(&db, Action::Play { hand: 0 }).unwrap();
        g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

        let me = g.player(Seat::First);
        assert_eq!(me.board.len(), 2, "the copy stays on my board");
        let copy = &me.board[1];
        assert_eq!(copy.card, CardId::new(11));
        assert_eq!((copy.atk, copy.life), (5, 5), "the printed stats");
    }

    /// 手札のコストが最小のカードから1枚を消滅させる効果は、最小のコストのカードだけを消滅させる [rule:leave.banish-hand]。
    #[test]
    fn banishing_the_cheapest_hand_card_takes_the_minimum_cost_only() {
        let db = watchers_db();
        let mut g = start(&db, &[BANISH_CHEAPEST, 1, 2, 3]);

        g.step(&db, Action::Play { hand: 0 }).unwrap();

        let me = g.player(Seat::First);
        assert_eq!(me.banished, vec![CardId::new(1)], "the cost 1 card");
        let hand: Vec<u32> = me.hand.iter().map(|h| h.card().raw()).collect();
        assert_eq!(hand, vec![2, 3], "the more expensive cards stay");
    }

    /// 手札のコストが変わっているときは、印刷のコストではなく今のコストで最小を選ぶ [rule:leave.banish-hand]。
    #[test]
    fn banishing_the_cheapest_hand_card_uses_the_current_cost() {
        let db = watchers_db();
        let mut g = start(&db, &[BANISH_CHEAPEST, 3, 2]);
        // 3コストのカードを2つ下げて1コストにする。印刷のコストなら2コストのカードが最小。
        player_mut(&mut g, Seat::First).hand[1].state_mut().cost = cardsim_core::Timed::settled(-2);

        g.step(&db, Action::Play { hand: 0 }).unwrap();

        let me = g.player(Seat::First);
        assert_eq!(me.banished, vec![CardId::new(3)], "the reduced-cost card");
        assert_eq!(me.hand.len(), 1, "the printed cost 2 card stays");
        assert_eq!(me.hand[0].card(), CardId::new(2));
    }

    /// 自分の場の証拠アミュレットを全部消滅させる効果は、そのタイプのアミュレットだけを消滅させる。
    #[test]
    fn banishing_my_evidence_leaves_the_other_amulets() {
        let db = watchers_db();
        let mut g = start(&db, &[]);
        add_amulet(&mut g, Seat::First, 51, EVIDENCE_AMULET, 3);
        add_amulet(&mut g, Seat::First, 52, PLAIN_AMULET, 3);
        player_mut(&mut g, Seat::First).hand = vec![make_hand_card(900, BANISH_MY_EVIDENCE)];

        g.step(&db, Action::Play { hand: 0 }).unwrap();

        let me = g.player(Seat::First);
        assert_eq!(me.board.len(), 1, "only the plain amulet stays");
        assert_eq!(me.board[0].card, CardId::new(PLAIN_AMULET));
        assert_eq!(me.banished, vec![CardId::new(EVIDENCE_AMULET)]);
    }
}

mod ordering {
    use crate::cards::watchers::*;
    use cardsim_core::effect::Event;
    use cardsim_core::effect::Target as EffectTarget;
    use cardsim_core::{
        Ability, Action, CardDb, CardDef, CardId, CardKind, ChoiceFilter, Effect, Pick, Seat,
        Trigger, ViewEvent, Watch,
    };

    const BANISHED_SELF: u32 = 850;
    const BANISH_OWN_FOLLOWER: u32 = 851;

    // 相手の見張りを働かせるにはフォロワーの消滅が必要なので、消滅時の能力を持つテスト用フォロワーを使う。
    fn banish_order_db() -> CardDb {
        let mut db = watchers_db();
        db.insert(CardDef {
            id: CardId::new(BANISHED_SELF),
            name: "banished trigger follower".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 3,
            abilities: vec![Ability::new(
                Watch::on(Event::Banished),
                Effect::Damage(EffectTarget::EnemyLeader, 1.into()),
            )],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(BANISH_OWN_FOLLOWER),
            name: "banish own follower".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![
                Ability::new(Trigger::Spell, Effect::Banish(EffectTarget::Chosen(0)))
                    .choose(ChoiceFilter::AllyFollower, 1),
            ],
            ..Default::default()
        });
        db
    }

    /// 場で消滅したカード自身の能力が見張りより先に働く [rule:leave.banished-trigger] [rule:resolve.subject-first]。
    /// 見張りはターンプレイヤーの側、消滅したカードの持ち主の側の順 [rule:leave.banished-watchers] [rule:leave.banished-watchers-enemy] [rule:resolve.side-order]。
    /// ターンプレイヤーの見張りは消滅直前の個体をコピーする [rule:copy.banished]。
    #[test]
    fn a_banished_follower_runs_its_own_ability_then_each_side_from_the_turn_player() {
        let db = banish_order_db();
        let mut g = start(&db, &[BANISH_ENEMY_CARD]);
        add_unit(&mut g, Seat::First, 50, BANISH_COPIER, 1, 3);
        add_unit(&mut g, Seat::Second, 60, BANISH_DRAWER, 1, 3);
        add_unit(&mut g, Seat::Second, 61, BANISHED_SELF, 3, 4);
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        let hand_before = g.player(Seat::Second).hand.len();
        let moments = g
            .step_recording(&db, Action::Choose(Pick::Enemy(1)))
            .expect("the follower is banished");
        let fired: Vec<u32> = moments
            .iter()
            .filter_map(|moment| match moment.event {
                ViewEvent::AbilityFired { card, .. } => Some(card.raw()),
                _ => None,
            })
            .collect();
        assert_eq!(
            fired,
            vec![BANISHED_SELF, BANISH_COPIER, BANISH_DRAWER],
            "the banished card, the turn player's watcher, then the owner's watcher"
        );
        assert_eq!(
            g.player(Seat::Second).hand.len(),
            hand_before + 1,
            "the owner's watcher drew 1"
        );
        let me = g.player(Seat::First);
        assert_eq!(me.board.len(), 2, "the opponent made a copy");
        let copy = &me.board[1];
        assert_eq!(copy.card, CardId::new(BANISHED_SELF));
        assert_eq!(
            (copy.atk, copy.life),
            (3, 4),
            "the copy has the banished individual's stats"
        );
    }
}

mod destruction_order {
    use crate::cards::rulings::*;
    use cardsim_core::effect::Event;
    use cardsim_core::{
        Ability, Action, Actor, CardDef, CardId, CardKind, Effect, Seat, Trigger, ViewEvent, Watch,
        Zone,
    };

    const WATCH_CREST: u32 = 600;
    const TURN_PLAYER_DEAD: u32 = 601;
    const OTHER_DEAD: u32 = 602;
    const HAND_LEFT_WATCH: u32 = 603;

    /// 両方の場で1体ずつ同時に破壊されると、ターンプレイヤーの場からカードごとに処理する [rule:lastword.destroyed-order]。
    /// 各カードでは自身の【ラストワード】→ ターンプレイヤーの側の見張り → 相手の側の見張り →「場を離れたとき」の順 [rule:lastword.destroyed-order] [rule:resolve.side-order]。
    /// 同時に破壊されたフォロワーの見張りは働かない。
    #[test]
    fn both_sides_destroyed_run_each_card_through_last_words_watchers_and_leaving() {
        let mut db = faq_db();
        let follower = |id: u32, abilities: Vec<Ability>| CardDef {
            id: CardId::new(id),
            name: format!("nested test {id}"),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities,
            ..Default::default()
        };
        db.insert(CardDef {
            id: CardId::new(WATCH_CREST),
            name: "nested destroy crest".to_string(),
            kind: CardKind::Crest,
            abilities: vec![Ability::new(
                Watch::on(Event::Destroyed)
                    .by(Actor::Either)
                    .kind(CardKind::Follower),
                Effect::Seq(Vec::new()),
            )],
            ..Default::default()
        });
        db.insert(follower(
            TURN_PLAYER_DEAD,
            vec![Ability::new(Trigger::last_words(), Effect::Seq(Vec::new()))],
        ));
        db.insert(follower(
            OTHER_DEAD,
            vec![
                Ability::new(Trigger::last_words(), Effect::Seq(Vec::new())),
                Ability::new(
                    Watch::on(Event::Destroyed)
                        .by(Actor::Either)
                        .kind(CardKind::Follower),
                    Effect::Seq(Vec::new()),
                ),
            ],
        ));
        db.insert(CardDef {
            id: CardId::new(HAND_LEFT_WATCH),
            name: "nested hand left watch".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![Ability::new(
                Watch::on(Event::Left)
                    .by(Actor::Ally)
                    .at(Zone::HAND)
                    .kind(CardKind::Follower),
                Effect::Seq(Vec::new()),
            )],
            ..Default::default()
        });
        let mut g = setup(&db, &[WIPE_FOLLOWERS, HAND_LEFT_WATCH]);
        player_mut(&mut g, Seat::Second).hand = vec![make_hand_card(950, HAND_LEFT_WATCH)];
        player_mut(&mut g, Seat::First).leader_area.crests = vec![crest_of(60, WATCH_CREST)];
        player_mut(&mut g, Seat::Second).leader_area.crests = vec![crest_of(61, WATCH_CREST)];
        player_mut(&mut g, Seat::First).board = vec![unit(10, TURN_PLAYER_DEAD, 1, 1)];
        player_mut(&mut g, Seat::Second).board = vec![unit(20, OTHER_DEAD, 1, 1)];
        let moments = g
            .step_recording(&db, Action::Play { hand: 0 })
            .expect("the spell destroys both followers");
        let fired: Vec<(Seat, u32)> = moments
            .iter()
            .filter_map(|moment| match moment.event {
                ViewEvent::AbilityFired { seat, card, .. }
                    if matches!(
                        card.raw(),
                        WATCH_CREST | TURN_PLAYER_DEAD | OTHER_DEAD | HAND_LEFT_WATCH
                    ) =>
                {
                    Some((seat, card.raw()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            fired,
            vec![
                (Seat::First, TURN_PLAYER_DEAD),
                (Seat::First, WATCH_CREST),
                (Seat::Second, WATCH_CREST),
                (Seat::First, HAND_LEFT_WATCH),
                (Seat::Second, OTHER_DEAD),
                (Seat::First, WATCH_CREST),
                (Seat::Second, WATCH_CREST),
                (Seat::Second, HAND_LEFT_WATCH),
            ],
            "each destroyed card runs last words, both sides' watchers, then leaving"
        );
        assert_eq!(
            moments
                .iter()
                .filter(|moment| matches!(
                    moment.event,
                    ViewEvent::AbilityFired { card, .. } if card.raw() == OTHER_DEAD
                ))
                .count(),
            1,
            "the other destroyed follower is not picked as a watcher"
        );
    }
}
