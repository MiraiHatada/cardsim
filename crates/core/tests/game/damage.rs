//! ダメージと回復 [rule:damage.distribute] ほか。

mod basic_rules {
    use crate::common::*;
    use cardsim_core::{Action, CardKind, Keywords, LeaderMarks, Seat, Target, Timed};

    // ドレイン：リーダーを攻撃したドレインのフォロワーは、与えたダメージだけ自分のリーダーを回復する。最大値20で止まる [rule:damage.heal-cap]。
    #[test]
    fn drain_heals_leader_capped_at_max_life() {
        let db = db();

        // ダメージを受けたリーダーを回復する
        {
            let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
            player_mut(&mut game, Seat::First).life = 15;
            player_mut(&mut game, Seat::First).board.push(make_unit(
                101,
                7,
                CardKind::Follower,
                2,
                3,
                Keywords::DRAIN,
                0,
            ));

            game.step(
                &db,
                Action::Attack {
                    attacker: 0,
                    target: Target::Leader,
                },
            )
            .unwrap();
            assert_eq!(game.player(Seat::First).life, 17);
            assert_eq!(game.player(Seat::Second).life, 18);
        }

        // 最大値（20）で止まる
        {
            let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
            player_mut(&mut game, Seat::First).life = 19;
            player_mut(&mut game, Seat::First).board.push(make_unit(
                101,
                7,
                CardKind::Follower,
                2,
                3,
                Keywords::DRAIN,
                0,
            ));

            game.step(
                &db,
                Action::Attack {
                    attacker: 0,
                    target: Target::Leader,
                },
            )
            .unwrap();
            assert_eq!(game.player(Seat::First).life, 20);
            assert_eq!(game.player(Seat::Second).life, 18);
        }
    }

    // ドレインは与えたダメージだけ回復する [rule:damage.drain-dealt]。
    #[test]
    fn drain_heals_nothing_when_the_follower_has_barrier() {
        let db = db();
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        player_mut(&mut game, Seat::First).life = 15;
        player_mut(&mut game, Seat::First).board.push(make_unit(
            101,
            7,
            CardKind::Follower,
            2,
            3,
            Keywords::DRAIN,
            0,
        ));
        player_mut(&mut game, Seat::Second).board.push(make_unit(
            102,
            11,
            CardKind::Follower,
            0,
            1,
            Keywords::BARRIER,
            0,
        ));

        game.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Follower(0),
            },
        )
        .unwrap();
        assert_eq!(
            game.player(Seat::First).life,
            15,
            "the barrier turns the 2 damage into 0"
        );
        assert_eq!(
            game.player(Seat::Second).board[0].life,
            1,
            "the follower takes no damage"
        );
        assert!(
            !game.player(Seat::Second).board[0]
                .keywords
                .contains(Keywords::BARRIER),
            "the barrier is spent"
        );
    }

    #[test]
    fn drain_heals_nothing_when_the_leader_has_barrier() {
        let db = db();
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        player_mut(&mut game, Seat::First).life = 15;
        player_mut(&mut game, Seat::First).board.push(make_unit(
            101,
            7,
            CardKind::Follower,
            2,
            3,
            Keywords::DRAIN,
            0,
        ));
        player_mut(&mut game, Seat::Second).leader_marks = Timed::settled(LeaderMarks::BARRIER);

        game.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Leader,
            },
        )
        .unwrap();
        assert_eq!(
            game.player(Seat::First).life,
            15,
            "the barrier turns the 2 damage into 0"
        );
        assert_eq!(
            game.player(Seat::Second).life,
            20,
            "the leader takes no damage"
        );
        assert!(
            !game
                .player(Seat::Second)
                .leader_marks
                .current(LeaderMarks::NONE)
                .contains(LeaderMarks::BARRIER),
            "the barrier is spent"
        );
    }

    #[test]
    fn drain_heals_nothing_against_a_barrier_that_also_absorbs_the_bonus() {
        // 【バリア】は受けるダメージの+1も防ぐので、攻撃は0ダメージになる [rule:damage.drain-dealt]。
        let db = db();
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        player_mut(&mut game, Seat::First).life = 15;
        player_mut(&mut game, Seat::First).board.push(make_unit(
            101,
            7,
            CardKind::Follower,
            2,
            3,
            Keywords::DRAIN,
            0,
        ));
        player_mut(&mut game, Seat::Second).leader_marks = Timed::settled(LeaderMarks::BARRIER);
        player_mut(&mut game, Seat::Second).leader_damage_taken_bonus = 1;

        game.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Leader,
            },
        )
        .unwrap();
        assert_eq!(
            game.player(Seat::First).life,
            15,
            "no damage was dealt, so no heal"
        );
        assert_eq!(
            game.player(Seat::Second).life,
            20,
            "the bonus does not go through the barrier"
        );
    }

    #[test]
    fn drain_heals_nothing_when_the_leader_ignores_the_damage() {
        // ダメージを無効にする能力を持つリーダーへの攻撃も0ダメージ [rule:damage.drain-dealt]。
        let db = db();
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        player_mut(&mut game, Seat::First).life = 15;
        player_mut(&mut game, Seat::First).board.push(make_unit(
            101,
            7,
            CardKind::Follower,
            2,
            3,
            Keywords::DRAIN,
            0,
        ));
        player_mut(&mut game, Seat::Second).leader_marks.grant(
            Seat::First,
            LeaderMarks::DAMAGE_CAP_0,
            LeaderMarks::NONE,
        );

        game.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Leader,
            },
        )
        .unwrap();
        assert_eq!(
            game.player(Seat::First).life,
            15,
            "the shield turns the 2 damage into 0"
        );
        assert_eq!(
            game.player(Seat::Second).life,
            20,
            "the leader takes no damage"
        );
    }

    #[test]
    fn drain_heals_the_damage_after_the_bonus() {
        // 受けるダメージを増やす能力で増えた分も与えたダメージなので回復する [rule:damage.drain-dealt]。
        let db = db();
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        player_mut(&mut game, Seat::First).life = 10;
        player_mut(&mut game, Seat::First).board.push(make_unit(
            101,
            7,
            CardKind::Follower,
            5,
            3,
            Keywords::DRAIN,
            0,
        ));
        player_mut(&mut game, Seat::Second).leader_damage_taken_bonus = 1;

        game.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Leader,
            },
        )
        .unwrap();
        assert_eq!(game.player(Seat::First).life, 16, "5 attack + 1 bonus");
        assert_eq!(
            game.player(Seat::Second).life,
            14,
            "the leader takes 5 attack + 1 bonus"
        );
    }

    // 相手フォロワーの体力より大きいダメージを与えたときも、体力で止めず攻撃力の分だけ回復する。
    // 攻撃力5で体力1のフォロワーを攻撃すると、体力を突き抜けた4も含めて5回復する [rule:damage.drain-dealt]。
    #[test]
    fn drain_heals_the_whole_attack_when_the_follower_has_less_life() {
        let db = db();
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        player_mut(&mut game, Seat::First).life = 10;
        player_mut(&mut game, Seat::First).board.push(make_unit(
            101,
            7,
            CardKind::Follower,
            5,
            3,
            Keywords::DRAIN,
            0,
        ));
        player_mut(&mut game, Seat::Second).board.push(make_unit(
            102,
            11,
            CardKind::Follower,
            0,
            1,
            Keywords::NONE,
            0,
        ));

        game.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Follower(0),
            },
        )
        .unwrap();
        assert_eq!(
            game.player(Seat::First).life,
            15,
            "the whole 5 is dealt, not the 1 life"
        );
        assert!(
            game.player(Seat::Second).board.is_empty(),
            "the follower is destroyed"
        );
    }

    /// リーダーの【バリア】を消費してからダメージの無効化を判定する [rule:damage.leader-barrier] [rule:damage.leader-barrier-and-shield]。
    /// 受けるダメージの加算は無効化されなかったときだけ適用する [rule:damage.plus-one-and-zero]。
    /// 適用順だけを確かめるため、【バリア】・無効化・加算をリーダーに直接設定し、テスト用のカードで攻撃する。
    #[test]
    fn a_leader_spends_barrier_then_uses_the_shield_then_applies_the_damage_bonus() {
        let db = db();
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        player_mut(&mut game, Seat::First).board = vec![
            make_unit(101, 4, CardKind::Follower, 2, 1, Keywords::STORM, 0),
            make_unit(102, 4, CardKind::Follower, 2, 1, Keywords::STORM, 0),
        ];
        let second = player_mut(&mut game, Seat::Second);
        second.leader_marks = Timed::settled(LeaderMarks::BARRIER);
        second
            .leader_marks
            .grant(Seat::First, LeaderMarks::DAMAGE_CAP_0, LeaderMarks::NONE);
        second.leader_damage_taken_bonus = 1;

        game.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Leader,
            },
        )
        .unwrap();
        let second = game.player(Seat::Second);
        assert_eq!(second.life, 20, "the barrier stops the first hit");
        assert!(
            !second
                .leader_marks
                .current(LeaderMarks::NONE)
                .contains(LeaderMarks::BARRIER),
            "the barrier is spent first"
        );
        assert_eq!(
            second.leader_marks.until(Seat::First),
            LeaderMarks::DAMAGE_CAP_0,
            "the shield is not consumed with the barrier"
        );

        game.step(
            &db,
            Action::Attack {
                attacker: 1,
                target: Target::Leader,
            },
        )
        .unwrap();
        assert_eq!(
            game.player(Seat::Second).life,
            20,
            "the shield still blocks the second hit and ignores the bonus"
        );

        end_turns(&mut game, &db, 2);
        game.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Leader,
            },
        )
        .unwrap();
        assert_eq!(
            game.player(Seat::Second).life,
            17,
            "after the shield expires, 2 attack + 1 bonus"
        );
    }
}

mod rulings {
    use crate::cards::rulings::*;

    use cardsim_core::{Action, Seat, ViewEvent};

    /// この盤面では相手のフォロワーとリーダーへの2ダメージを同じ段で与えても、別々の段で与えても、観測できる状態は変わらない [rule:damage.followers-and-leader]。
    /// 相手のリーダーの体力が0以下になる場合も確かめる。
    /// 段の中で変わるのはリーダー → フォロワーの順だけ。「ダメージを受けたとき」の順は [rule:damage.simultaneous-trigger-order] を参照する。
    /// 決着したら処理待ちを捨てるので【ラストワード】はどちらでも働かない。
    #[test]
    fn the_one_step_and_the_two_step_forms_leave_the_same_state() {
        let db = faq_db();
        let state = |spell: u32, enemy_life: i32| {
            let mut g = setup(&db, &[spell]);
            player_mut(&mut g, Seat::Second).life = enemy_life;
            player_mut(&mut g, Seat::Second).board = vec![unit(300, LW_HEAL, 1, 2)];
            play(&mut g, &db, 0);
            (
                g.phase,
                g.player(Seat::First).life,
                g.player(Seat::Second).life,
                g.player(Seat::Second)
                    .board
                    .iter()
                    .map(|u| (u.card, u.life))
                    .collect::<Vec<_>>(),
            )
        };
        // 相手のリーダーがそのフォロワーと同じ段で死ぬと、ゲームが終わり、ラストワードは働かない。
        assert_eq!(state(TWO_STEP_DAMAGE, 1), state(ONE_STEP_DAMAGE, 1));
        // リーダーが生き残るなら、フォロワーは破壊され、そのラストワードは能力の後にリーダーを回復する。
        assert_eq!(state(TWO_STEP_DAMAGE, 20), state(ONE_STEP_DAMAGE, 20));
    }

    /// フォロワーとリーダーの両方にダメージを与えてから破壊する [rule:damage.followers-and-leader]。
    /// フォロワーへのダメージだけを先に処理すると、破壊がリーダーへのダメージより先に記録される。
    #[test]
    fn the_follower_and_leader_damage_land_before_any_destruction() {
        let db = faq_db();
        let mut g = setup(&db, &[ONE_STEP_DAMAGE]);
        let follower = unit(300, LW_HEAL, 1, 2);
        let id = follower.id;
        player_mut(&mut g, Seat::Second).board = vec![follower];
        let moments = g
            .step_recording(&db, Action::Play { hand: 0 })
            .expect("playable");
        let events: Vec<ViewEvent> = moments.iter().map(|moment| moment.event).collect();
        let index = |predicate: &dyn Fn(&ViewEvent) -> bool| {
            events
                .iter()
                .position(predicate)
                .expect("the event is recorded")
        };
        let leader = index(&|event| {
            matches!(
                *event,
                ViewEvent::LeaderDamaged {
                    seat: Seat::Second,
                    amount: 2
                }
            )
        });
        let follower_hit = index(
            &|event| matches!(*event, ViewEvent::UnitDamaged { unit, amount } if unit == id && amount == 2),
        );
        let destroyed =
            index(&|event| matches!(*event, ViewEvent::Destroyed { unit, .. } if unit == id));
        assert!(leader < destroyed, "leader damage lands before destruction");
        assert!(
            follower_hit < destroyed,
            "follower damage lands before destruction"
        );

        // リーダーが0になっても、同じ段のフォロワーへのダメージは入る。
        let mut g = setup(&db, &[ONE_STEP_DAMAGE]);
        player_mut(&mut g, Seat::Second).life = 1;
        let follower = unit(300, LW_HEAL, 1, 2);
        let id = follower.id;
        player_mut(&mut g, Seat::Second).board = vec![follower];
        let moments = g
            .step_recording(&db, Action::Play { hand: 0 })
            .expect("playable");
        let events: Vec<ViewEvent> = moments.iter().map(|moment| moment.event).collect();
        assert!(events.iter().any(|event| matches!(
            *event,
            ViewEvent::UnitDamaged { unit, amount } if unit == id && amount == 2
        )));
        assert!(events.iter().any(|event| matches!(
            *event,
            ViewEvent::LeaderDamaged {
                seat: Seat::Second,
                amount: 2
            }
        )));
    }
}

mod zone_moves {
    use crate::cards::zone_moves::*;

    use cardsim_core::{Keywords, Seat};

    // ----- ダメージの割りふり ----------------------------------------------------

    #[test]
    fn split_damage_fills_oldest_first_and_dumps_the_rest_on_the_last() {
        let db = mech_db();
        let mut g = setup(&db, &[SPLIT5]);
        player_mut(&mut g, Seat::Second).board =
            vec![unit(500, 1, 4), unit(501, 1, 4), unit(502, 1, 4)];
        play(&mut g, &db, 0);
        // 最も古いものに4（破壊）、2番目に1、3番目には無し。
        assert_eq!(lives(&g, Seat::Second), vec![3, 4]);

        let mut g = setup(&db, &[SPLIT5]);
        player_mut(&mut g, Seat::Second).board = vec![unit(500, 1, 1), unit(501, 1, 1)];
        play(&mut g, &db, 0);
        // 余りはリーダーではなく最後のフォロワーへ。
        assert!(g.player(Seat::Second).board.is_empty());
        assert_eq!(g.player(Seat::Second).life, 20);
    }

    #[test]
    fn split_damage_share_is_absorbed_by_barrier() {
        let db = mech_db();
        let mut g = setup(&db, &[SPLIT5]);
        let mut shielded = unit(500, 1, 3);
        shielded.keyword_parts = cardsim_core::Timed::settled(Keywords::BARRIER);
        shielded.refresh_keywords();
        player_mut(&mut g, Seat::Second).board = vec![shielded, unit(501, 1, 5)];
        play(&mut g, &db, 0);
        // バリア持ちのフォロワーは取り分3をバリアで受け、2番目のフォロワーに届くのは2だけ。
        assert_eq!(lives(&g, Seat::Second), vec![3, 3]);
    }

    #[test]
    fn split_damage_without_followers_does_nothing() {
        // フォロワーだけに割りふる形は、対象のフォロワーがいなければ何も起きない [rule:damage.distribute-zero]。
        let db = mech_db();
        let mut g = setup(&db, &[SPLIT5]);
        play(&mut g, &db, 0);
        assert_eq!(g.player(Seat::Second).life, 20);
    }
}

mod watchers {
    use crate::cards::watchers::*;

    use cardsim_core::{Action, Seat};

    // ----- ダメージを受けて生き残ったとき ------------------------------

    #[test]
    fn surviving_damage_works_and_zero_damage_counts() {
        let db = watchers_db();
        let mut g = start(&db, &[PING_ALLY, PING_ZERO, NOTHING, NOTHING]);
        add_unit(&mut g, Seat::First, 50, SCORNFUL_YES, 2, 5);
        let deck_before = g.player(Seat::First).deck.len();
        g.step(&db, Action::Play { hand: 0 }).expect("1 damage");
        assert_eq!(g.player(Seat::First).board[0].life, 4);
        assert_eq!(
            g.player(Seat::First).deck.len(),
            deck_before - 1,
            "survived, so it draws 1"
        );
        // 0ダメージでも「ダメージを受けた」に数える [rule:damage.survived]。
        g.step(&db, Action::Play { hand: 0 }).expect("0 damage");
        assert_eq!(g.player(Seat::First).board[0].life, 4);
        assert_eq!(
            g.player(Seat::First).deck.len(),
            deck_before - 2,
            "works on 0 damage too"
        );
    }

    #[test]
    fn a_lethal_damage_does_not_trigger() {
        let db = watchers_db();
        let mut g = start(&db, &[PING_ALLY, PING_ALLY, NOTHING, NOTHING]);
        add_unit(&mut g, Seat::First, 50, SCORNFUL_YES, 2, 1);
        let deck_before = g.player(Seat::First).deck.len();
        g.step(&db, Action::Play { hand: 0 }).expect("lethal");
        assert!(g.player(Seat::First).board.is_empty(), "destroyed");
        assert_eq!(g.player(Seat::First).deck.len(), deck_before, "no draw");
    }

    #[test]
    fn the_damage_of_a_clash_counts() {
        // 《FAQ:kxo71qkfh》：交戦のダメージでも働く。
        let db = watchers_db();
        let mut g = start(&db, &[1, 2, 3, 4]);
        add_unit(&mut g, Seat::First, 50, SCORNFUL_YES, 2, 5);
        add_unit(&mut g, Seat::Second, 60, 11, 2, 5);
        let before = g.player(Seat::First).hand.len();
        g.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: cardsim_core::Target::Follower(0),
            },
        )
        .expect("attack");
        assert_eq!(g.player(Seat::Second).board[0].life, 3, "5 - 2");
        assert_eq!(
            g.player(Seat::First).hand.len(),
            before + 1,
            "clash damage also draws 1"
        );
    }

    #[test]
    fn the_watcher_form_fires_for_another_follower() {
        let db = watchers_db();
        let mut g = start(&db, &[PING_ALLY, PING_ALLY, NOTHING, NOTHING]);
        add_unit(&mut g, Seat::First, 50, SCORNFUL_YES, 2, 5);
        give_crest(&mut g, 70, GALMIEUX_CREST);
        player_mut(&mut g, Seat::First).life = 15;
        g.step(&db, Action::Play { hand: 0 }).expect("damage");
        assert_eq!(
            g.player(Seat::First).life,
            16,
            "an own follower survived, so it heals"
        );
    }
}

mod splits_and_transforms {
    use crate::cards::splits_and_transforms::*;

    use cardsim_core::Target as AttackTarget;
    use cardsim_core::effect::Target as EffectTarget;
    use cardsim_core::{
        Ability, Action, CardDef, CardId, CardKind, Effect, Keywords, LeaderMarks, Seat, Timed,
        Trigger, ViewEvent,
    };

    // ----- 割りふりの余りをリーダーへ -----------------------------------

    #[test]
    fn a_split_that_includes_the_leader_gives_it_the_rest() {
        // 《FAQ:0fdbhak6u8》の例：(card:90024310)4ダメージ、相手フォロワーの体力が古い順に2・1なら、2・1ダメージを与え、残りの1をリーダーへ。
        let db = splits_and_transforms_db();
        let mut g = start(&db, &[AFTERGLOW, 1, 2, 3]);
        enemy_unit(&mut g, 60, 11, 1, 2);
        enemy_unit(&mut g, 61, 11, 1, 1);
        g.step(&db, Action::Play { hand: 0 })
            .expect("play afterglow");
        let opp = g.player(Seat::Second);
        assert_eq!(opp.life, 19, "the remaining 1 goes to the leader");
        assert!(
            opp.board.is_empty(),
            "both take their life and are destroyed"
        );
    }

    /// (card:10363210) の【ラストワード】では、体力2のフォロワーに2ダメージ、余りの2ダメージはリーダーへ [rule:damage.distribute-with-leader]。
    /// 記録はリーダーへのダメージ → フォロワーへのダメージ → 破壊 → 自分のリーダーの回復の順 [rule:resolve.step-check]。
    #[test]
    fn glint_last_word_damages_the_leader_then_the_follower_then_heals() {
        const GLINT: u32 = 780;
        const BREAK_AMULETS: u32 = 781;
        let mut db = splits_and_transforms_db();
        db.insert(CardDef {
            id: CardId::new(GLINT),
            name: "glint test amulet".to_string(),
            kind: CardKind::Amulet,
            cost: 4,
            abilities: vec![Ability::new(
                Trigger::last_words(),
                Effect::Seq(vec![
                    Effect::SplitDamage(EffectTarget::EnemyFollowersAndLeader, 4.into()),
                    Effect::Heal(EffectTarget::OwnLeader, 4.into()),
                ]),
            )],
            ..Default::default()
        });
        db.insert(spell(
            BREAK_AMULETS,
            1,
            vec![Ability::new(
                Trigger::Spell,
                Effect::Destroy(EffectTarget::AllyAmulets),
            )],
        ));
        let mut g = start(&db, &[BREAK_AMULETS, 1, 2, 3]);
        let glint = make_unit(50, GLINT, CardKind::Amulet, 0, 0, Keywords::NONE, 0);
        player_mut(&mut g, Seat::First).board.push(glint);
        player_mut(&mut g, Seat::First).life = 16;
        let enemy = enemy_unit(&mut g, 60, 2, 2, 2);
        let moments = g
            .step_recording(&db, Action::Play { hand: 0 })
            .expect("play the amulet breaker");
        let events: Vec<ViewEvent> = moments.iter().map(|moment| moment.event).collect();
        let find = |predicate: &dyn Fn(&ViewEvent) -> bool| {
            events
                .iter()
                .position(predicate)
                .expect("the event is recorded")
        };
        let leader_damage = find(&|event| {
            matches!(
                *event,
                ViewEvent::LeaderDamaged {
                    seat: Seat::Second,
                    amount: 2
                }
            )
        });
        let follower_damage = find(
            &|event| matches!(*event, ViewEvent::UnitDamaged { unit, amount: 2 } if unit == enemy),
        );
        let follower_destroyed =
            find(&|event| matches!(*event, ViewEvent::Destroyed { unit, .. } if unit == enemy));
        let heal = find(&|event| {
            matches!(
                *event,
                ViewEvent::LeaderHealed {
                    seat: Seat::First,
                    amount: 4
                }
            )
        });
        assert!(leader_damage < follower_damage);
        assert!(follower_damage < follower_destroyed);
        assert!(follower_destroyed < heal);
        assert_eq!(g.player(Seat::First).life, 20);
        assert!(g.player(Seat::Second).board.is_empty());
        assert_eq!(g.player(Seat::Second).life, 18);
    }

    #[test]
    fn a_split_with_the_leader_leaves_the_last_follower_with_its_share() {
        // 余りは最後のフォロワーではなくリーダーへ（フォロワーだけの割りふりとの違い）。
        let db = splits_and_transforms_db();
        let mut g = start(&db, &[AFTERGLOW, 1, 2, 3]);
        enemy_unit(&mut g, 60, 11, 1, 1);
        enemy_unit(&mut g, 61, 11, 1, 2);
        g.step(&db, Action::Play { hand: 0 })
            .expect("play afterglow");
        let opp = g.player(Seat::Second);
        assert!(opp.board.is_empty());
        assert_eq!(opp.life, 19, "the 1 left after 1 + 2 goes to the leader");
    }

    /// 割りふりで取り分が0の対象にはダメージを与えない（【バリア】も残る） [rule:damage.distribute-zero]。
    /// 実機：(card:10363210) の4ダメージがすべてフォロワーに割りふられると、リーダーの【バリア】は残った。
    #[test]
    fn a_split_with_zero_share_spares_the_target_and_its_barrier() {
        let db = splits_and_transforms_db();
        let mut g = start(&db, &[AFTERGLOW, 1, 2, 3]);
        enemy_unit(&mut g, 60, 11, 1, 4);
        enemy_unit(&mut g, 61, 11, 1, 4);
        player_mut(&mut g, Seat::Second).board[1].keyword_parts =
            cardsim_core::Timed::settled(Keywords::BARRIER);
        player_mut(&mut g, Seat::Second).board[1].refresh_keywords();
        player_mut(&mut g, Seat::Second).leader_marks = Timed::settled(LeaderMarks::BARRIER);
        g.step(&db, Action::Play { hand: 0 })
            .expect("play afterglow");
        let opp = g.player(Seat::Second);
        assert_eq!(
            opp.board.len(),
            1,
            "the second follower's share is 0, so it is untouched"
        );
        assert_eq!(opp.board[0].life, 4);
        assert!(
            opp.board[0].keywords.contains(Keywords::BARRIER),
            "a 0 share leaves the barrier"
        );
        assert_eq!(opp.life, 20, "the remaining 0 is not dealt to the leader");
        assert!(
            opp.leader_marks
                .current(LeaderMarks::NONE)
                .contains(LeaderMarks::BARRIER),
            "0 damage leaves the leader's barrier"
        );
    }

    #[test]
    fn a_barrier_takes_its_share_and_the_rest_does_not_move_on() {
        // 【バリア】を持つフォロワーにも体力分が割りふられ、そのフォロワーはバリアでダメージを防ぐ（防いだ分は次のフォロワーに回らない） [rule:damage.distribute-barrier]。
        let db = splits_and_transforms_db();
        let mut g = start(&db, &[AFTERGLOW, 1, 2, 3]);
        enemy_unit(&mut g, 60, 11, 1, 3);
        player_mut(&mut g, Seat::Second).board[0].keyword_parts =
            cardsim_core::Timed::settled(Keywords::BARRIER);
        player_mut(&mut g, Seat::Second).board[0].refresh_keywords();
        enemy_unit(&mut g, 61, 11, 1, 1);
        g.step(&db, Action::Play { hand: 0 })
            .expect("play afterglow");
        let opp = g.player(Seat::Second);
        let first = &opp.board[0];
        assert_eq!(
            (first.life, first.keywords.contains(Keywords::BARRIER)),
            (3, false),
            "3 is assigned, the barrier stops it and is lost"
        );
        assert_eq!(
            opp.board.len(),
            1,
            "the last follower takes 1 and is destroyed"
        );
        assert_eq!(
            opp.life, 20,
            "the barrier's share does not move on to the leader"
        );
    }

    #[test]
    fn a_split_counts_the_amulets_it_destroyed() {
        // 仮のカード（`SKULLFAIN`）：
        // 自分のアミュレットをすべて破壊してから、X = 破壊した枚数で相手のフォロワーとリーダーすべてに割りふる（破壊した枚数を数える形と、リーダーを含む割りふりを合わせた効果）。
        let db = splits_and_transforms_db();
        let mut g = start(&db, &[SKULLFAIN, 1, 2, 3]);
        let id = g.alloc_id();
        let amulet = make_unit_with_id(id, 9, CardKind::Amulet, 0, 0, Keywords::NONE, 0);
        player_mut(&mut g, Seat::First).board.push(amulet);
        let id = g.alloc_id();
        let amulet = make_unit_with_id(id, 9, CardKind::Amulet, 0, 0, Keywords::NONE, 0);
        player_mut(&mut g, Seat::First).board.push(amulet);
        let enemy = g.alloc_id();
        let unit = make_unit_with_id(enemy, 11, CardKind::Follower, 1, 1, Keywords::NONE, 0);
        player_mut(&mut g, Seat::Second).board.push(unit);
        g.step(&db, Action::Play { hand: 0 })
            .expect("play skulffain");
        let me = g.player(Seat::First);
        assert_eq!(
            me.board
                .iter()
                .filter(|u| u.kind == CardKind::Amulet)
                .count(),
            0,
            "the amulets were destroyed"
        );
        let opp = g.player(Seat::Second);
        assert!(opp.board.is_empty(), "1 of X = 2 destroys the follower");
        assert_eq!(opp.life, 19, "the remaining 1 goes to the leader");
    }

    // ----- リーダーの【バリア】 -----------------------------------------

    #[test]
    fn the_temple_gives_the_leader_a_barrier_that_takes_one_damage_event() {
        // (card:10362210)：破壊されたとき自分のリーダーを2回復し、自分のリーダーに【バリア】を与える。
        // バリアは1回働いたら失う。リーダーのバリアもある [rule:damage.leader-barrier]。
        let db = splits_and_transforms_db();
        let mut g = start(&db, &[TEMPLE, 1, 2, 3]);
        player_mut(&mut g, Seat::First).life = 15;
        g.step(&db, Action::Play { hand: 0 }).expect("play temple");
        player_mut(&mut g, Seat::First).board[0].countdown = Some(1);
        end_turns(&mut g, &db, 2); // 自分のターン開始でカウントが0になり、破壊される
        let me = g.player(Seat::First);
        assert_eq!(me.life, 17, "heals 2");
        assert!(
            me.leader_marks
                .current(LeaderMarks::NONE)
                .contains(LeaderMarks::BARRIER),
            "the own leader has barrier"
        );
        // 相手の【疾走】のフォロワーに攻撃させても、最初の1回は0ダメージ。
        enemy_unit(&mut g, 60, 4, 2, 1);
        end_turns(&mut g, &db, 1);
        g.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: AttackTarget::Leader,
            },
        )
        .expect("attack the leader");
        let me = g.player(Seat::First);
        assert_eq!(me.life, 17, "the barrier turns the 2 damage into 0");
        assert!(
            !me.leader_marks
                .current(LeaderMarks::NONE)
                .contains(LeaderMarks::BARRIER),
            "lost after working once"
        );
        // 2回目は通る。
        end_turns(&mut g, &db, 2);
        g.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: AttackTarget::Leader,
            },
        )
        .expect("attack again");
        assert_eq!(
            g.player(Seat::First).life,
            15,
            "the second one goes through"
        );
    }
}

/// リーダーの被ダメージによる誘発と、ターン内にダメージを受けたかの判定。
mod leader_damaged {
    use crate::cards::builders::*;
    use cardsim_core::Target as AttackTarget;
    use cardsim_core::effect::{Event, Target};
    use cardsim_core::{Ability, Action, CardDb, Cond, Effect, LeaderMarks, Seat, Timed, Watch};

    const WATCHER: u32 = 500;
    const PING_ALL: u32 = 501;
    const PING_ALL_TWICE: u32 = 502;
    const IF_DAMAGED: u32 = 503;
    const PING_OWN: u32 = 504;

    fn test_db() -> CardDb {
        let ping = || Effect::Damage(Target::AllLeaders, 1.into());
        db_with([
            // 誘発の回数は相手リーダーの回復量で確かめる。
            crest(
                WATCHER,
                None,
                vec![Ability::new(
                    Watch::on(Event::LeaderDamaged),
                    Effect::Heal(Target::EnemyLeader, 1.into()),
                )],
            ),
            spell(PING_ALL, ping()),
            spell(PING_ALL_TWICE, Effect::Seq(vec![ping(), ping()])),
            spell(
                IF_DAMAGED,
                Effect::If(
                    Cond::OwnLeaderDamagedThisTurn,
                    Box::new(Effect::Damage(Target::EnemyLeader, 5.into())),
                ),
            ),
            spell(PING_OWN, Effect::Damage(Target::OwnLeader, 1.into())),
        ])
    }

    /// 与えた回数だけ積む [rule:damage.leader-damaged-trigger]。
    #[test]
    fn each_damage_to_the_leader_fires_the_ability_once() {
        let db = test_db();
        for (card, times) in [(PING_ALL, 1), (PING_ALL_TWICE, 2)] {
            let mut g = setup(&db, &[card]);
            player_mut(&mut g, Seat::First)
                .leader_area
                .crests
                .push(crest_of(1, WATCHER));
            player_mut(&mut g, Seat::Second).life = 10;
            play(&mut g, &db, 0);
            // 相手リーダーの体力はダメージ1と回復1が同じ回数なので変わらない。
            assert_eq!(g.player(Seat::Second).life, 10, "{times} times");
            assert_eq!(g.player(Seat::First).life, 20 - times);
        }
    }

    #[test]
    fn damage_to_the_opponent_leader_does_not_fire_it() {
        let db = test_db();
        let mut g = setup(&db, &[1]);
        player_mut(&mut g, Seat::First)
            .leader_area
            .crests
            .push(crest_of(1, WATCHER));
        player_mut(&mut g, Seat::First).board = vec![unit(600, 1, 3, 3)];
        player_mut(&mut g, Seat::Second).life = 10;
        g.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: AttackTarget::Leader,
            },
        )
        .unwrap();
        assert_eq!(g.player(Seat::Second).life, 7, "no heal");
    }

    /// 【バリア】で0になったダメージも数える [rule:damage.leader-damaged-zero]。
    #[test]
    fn a_zero_damage_counts_for_the_ability_and_the_condition() {
        let db = test_db();
        let mut g = setup(&db, &[PING_OWN, IF_DAMAGED]);
        let me = player_mut(&mut g, Seat::First);
        me.leader_marks = Timed::settled(LeaderMarks::BARRIER);
        me.leader_area.crests.push(crest_of(1, WATCHER));
        player_mut(&mut g, Seat::Second).life = 10;
        play(&mut g, &db, 0);
        assert_eq!(g.player(Seat::First).life, 20, "the barrier absorbed it");
        assert_eq!(g.player(Seat::Second).life, 11, "the ability fired");
        play(&mut g, &db, 0);
        assert_eq!(g.player(Seat::Second).life, 6, "the condition holds");
    }

    /// ターンの開始で数え直し、相手のターンに受けた分は持ち越さない [rule:damage.leader-damaged-this-turn]。
    #[test]
    fn the_condition_is_reset_at_every_turn_start() {
        let db = test_db();
        let mut g = setup(&db, &[IF_DAMAGED]);
        play(&mut g, &db, 0);
        assert_eq!(g.player(Seat::Second).life, 20, "not damaged yet");

        let mut g = setup(&db, &[PING_OWN, IF_DAMAGED]);
        play(&mut g, &db, 0);
        g.step(&db, Action::EndTurn).unwrap();
        g.step(&db, Action::EndTurn).unwrap();
        let me = player_mut(&mut g, Seat::First);
        me.pp = 10;
        let at = me
            .hand
            .iter()
            .position(|c| c.seen().unwrap().0.raw() == IF_DAMAGED)
            .unwrap();
        play(&mut g, &db, at);
        assert_eq!(g.player(Seat::Second).life, 20, "the damage was last turn");

        // 相手のターンに自分のリーダーがダメージを受けても、次の自分のターンには条件を満たさない。
        let mut g = setup(&db, &[IF_DAMAGED]);
        g.step(&db, Action::EndTurn).unwrap();
        let opp = player_mut(&mut g, Seat::Second);
        opp.hand = vec![make_hand_card(950, PING_ALL)];
        opp.pp = 10;
        play(&mut g, &db, 0);
        assert!(g.player(Seat::First).tally.leader_damaged_this_turn);
        g.step(&db, Action::EndTurn).unwrap();
        let at = g
            .player(Seat::First)
            .hand
            .iter()
            .position(|c| c.seen().unwrap().0.raw() == IF_DAMAGED)
            .unwrap();
        player_mut(&mut g, Seat::First).pp = 10;
        play(&mut g, &db, at);
        assert_eq!(g.player(Seat::Second).life, 19, "only the ping to both");
    }
}
