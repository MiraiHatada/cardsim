//! 進化・超進化 [rule:evolve.points] ほか。

mod basic_rules {
    use crate::common::*;
    use cardsim_core::effect::Target as EffectTarget;
    use cardsim_core::effect::{Event, EvolveKind, FaithDef, FaithGain};
    use cardsim_core::state::Faith;
    use cardsim_core::{
        Ability, Action, Actor, CardDb, CardDef, CardId, CardKind, Crest, Effect, Evolution,
        EvolutionKind, EvolutionMethod, Gained, Game, Keywords, Seat, Target, Tribes, Trigger,
        Until, ViewEvent, Watch, Zone,
    };

    /// 0コストのスペル。自分のフォロワーすべては能力すべてを失う。
    const LOSE_ABILITIES: u32 = 120;
    /// 0コストのスペル。自分のフォロワーすべてはターン終了まで【突進】を持つ。
    const TEMP_RUSH: u32 = 121;
    /// 0コストのスペル。自分のフォロワーすべてはテストのカード11（4/4）に変身する。
    const TRANSFORM: u32 = 122;
    /// 2/2。能力の喪失を確かめるため、印刷された能力を持つ。
    const ABLED: u32 = 123;

    /// 進化の攻撃権を確かめるためのスペルとフォロワーを足したカードDB。
    fn rules_db() -> CardDb {
        let mut db = db();
        let spell = |id: u32, effect: Effect| CardDef {
            id: CardId::new(id),
            name: format!("test spell {id}"),
            kind: CardKind::Spell,
            cost: 0,
            abilities: vec![Ability::new(Trigger::Spell, effect)],
            ..Default::default()
        };
        db.insert(spell(
            LOSE_ABILITIES,
            Effect::LoseAbilities(EffectTarget::AllyFollowers),
        ));
        db.insert(spell(
            TEMP_RUSH,
            Effect::Grant(
                EffectTarget::AllyFollowers,
                Keywords::RUSH.until(Until::EndOfTurn),
            ),
        ));
        db.insert(spell(
            TRANSFORM,
            Effect::Transform(EffectTarget::AllyFollowers, CardId::new(11)),
        ));
        db.insert(CardDef {
            id: CardId::new(ABLED),
            name: "follower cost 2, 2/2 last words: draw 1".to_string(),
            kind: CardKind::Follower,
            cost: 2,
            atk: 2,
            life: 2,
            abilities: vec![Ability::new(Trigger::last_words(), Effect::Draw(1.into()))],
            ..Default::default()
        });
        db
    }

    // 進化できる時：先攻は自分の5ターン目から、後攻は4ターン目から。
    // 進化すると+2/+2され、場に出たターンにもフォロワーを攻撃できる。【突進】は得ない [rule:evolve.bonus]。
    // 進化にはEPを使い、1ターンに1回だけ行える [rule:evolve.once-per-turn]。
    #[test]
    fn evolve_timing_and_effects() {
        let db = db();

        // 先攻の時：4ターン目（できない）と5ターン目（できる）
        {
            let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
            player_mut(&mut game, Seat::First).turns_taken = 4;
            player_mut(&mut game, Seat::First).board.push(make_unit(
                101,
                2,
                CardKind::Follower,
                2,
                2,
                Keywords::NONE,
                0,
            ));
            assert!(
                !game
                    .legal_actions(&db)
                    .contains(&Action::Evolve { unit: 0 })
            );

            player_mut(&mut game, Seat::First).turns_taken = 5;
            assert!(
                game.legal_actions(&db)
                    .contains(&Action::Evolve { unit: 0 })
            );
        }

        // 後攻の時：3ターン目（できない）と4ターン目（できる）
        {
            let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
            game.step(&db, Action::EndTurn).unwrap(); // 後攻
            player_mut(&mut game, Seat::Second).turns_taken = 3;
            player_mut(&mut game, Seat::Second).board.push(make_unit(
                201,
                2,
                CardKind::Follower,
                2,
                2,
                Keywords::NONE,
                0,
            ));
            assert!(
                !game
                    .legal_actions(&db)
                    .contains(&Action::Evolve { unit: 0 })
            );

            player_mut(&mut game, Seat::Second).turns_taken = 4;
            assert!(
                game.legal_actions(&db)
                    .contains(&Action::Evolve { unit: 0 })
            );
        }

        // 進化で+2/+2され、EPが1減り、同じターンに再度進化できないことを確かめる。攻撃権は進化の状態から決まり、【突進】のキーワードは立たない。
        {
            let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
            let turn = game.turn;
            let p1 = player_mut(&mut game, Seat::First);
            p1.turns_taken = 5;
            p1.board.clear();
            p1.board.push(make_unit(
                101,
                2,
                CardKind::Follower,
                2,
                2,
                Keywords::NONE,
                turn,
            ));
            p1.board.push(make_unit(
                102,
                2,
                CardKind::Follower,
                2,
                2,
                Keywords::NONE,
                turn,
            ));

            player_mut(&mut game, Seat::Second).board.push(make_unit(
                201,
                2,
                CardKind::Follower,
                2,
                2,
                Keywords::NONE,
                0,
            ));

            assert_eq!(game.player(Seat::First).ep, 2);

            let legal_before = game.legal_actions(&db);
            assert!(!legal_before.contains(&Action::Attack {
                attacker: 0,
                target: Target::Leader
            }));
            assert!(!legal_before.contains(&Action::Attack {
                attacker: 0,
                target: Target::Follower(0)
            }));

            game.step(&db, Action::Evolve { unit: 0 }).unwrap();

            let p1_after = game.player(Seat::First);
            assert_eq!(p1_after.ep, 1);
            assert!(p1_after.evolved_this_turn);

            let u = &p1_after.board[0];
            assert_eq!(u.atk, 4);
            assert_eq!(u.life, 4);
            assert_eq!(u.max_life, 4);
            assert_eq!(u.evolution, Evolution::Evolved);
            assert!(!u.keywords.contains(Keywords::RUSH));

            let legal_after = game.legal_actions(&db);
            assert!(legal_after.contains(&Action::Attack {
                attacker: 0,
                target: Target::Follower(0)
            }));
            assert!(!legal_after.contains(&Action::Attack {
                attacker: 0,
                target: Target::Leader
            }));

            assert!(!legal_after.contains(&Action::Evolve { unit: 0 }));
            assert!(!legal_after.contains(&Action::Evolve { unit: 1 }));
        }
    }

    // 超進化できる時：先攻は自分の7ターン目から、後攻は6ターン目から。+3/+3。
    // フォロワーへの攻撃ではダメージを受けず、攻撃でフォロワーを破壊すると相手のリーダーへ1ダメージ（ぶっとび）。
    // 進化と超進化は合わせて1ターンに1回まで。
    #[test]
    fn super_evolve_timing_and_effects() {
        let db = db();

        // 先攻の時：6ターン目（できない）と7ターン目（できる）
        {
            let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
            player_mut(&mut game, Seat::First).turns_taken = 6;
            player_mut(&mut game, Seat::First).board.push(make_unit(
                101,
                2,
                CardKind::Follower,
                2,
                2,
                Keywords::NONE,
                0,
            ));
            assert!(
                !game
                    .legal_actions(&db)
                    .contains(&Action::SuperEvolve { unit: 0 })
            );

            player_mut(&mut game, Seat::First).turns_taken = 7;
            assert!(
                game.legal_actions(&db)
                    .contains(&Action::SuperEvolve { unit: 0 })
            );
        }

        // 後攻の時：5ターン目（できない）と6ターン目（できる）
        {
            let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
            game.step(&db, Action::EndTurn).unwrap(); // 後攻
            player_mut(&mut game, Seat::Second).turns_taken = 5;
            player_mut(&mut game, Seat::Second).board.push(make_unit(
                201,
                2,
                CardKind::Follower,
                2,
                2,
                Keywords::NONE,
                0,
            ));
            assert!(
                !game
                    .legal_actions(&db)
                    .contains(&Action::SuperEvolve { unit: 0 })
            );

            player_mut(&mut game, Seat::Second).turns_taken = 6;
            assert!(
                game.legal_actions(&db)
                    .contains(&Action::SuperEvolve { unit: 0 })
            );
        }

        // 超進化で+3/+3され、出たばかりのターンのうちに相手のフォロワーへ攻撃できる（【突進】のキーワードは持たない）ことを確かめる。
        // フォロワーとの戦闘でダメージを受けず、ぶっとびが働き、SEPが1減り、同じターンに再度超進化できないことも確かめる。
        // [rule:evolve.super-sep-cost] [rule:evolve.super-rules-kept] [rule:evolve.once-per-turn] [rule:evolve.super-bonus] [rule:evolve.super-knockout]。
        {
            let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
            let turn = game.turn;
            let p1 = player_mut(&mut game, Seat::First);
            p1.turns_taken = 7;
            p1.board.clear();
            p1.board.push(make_unit(
                101,
                2,
                CardKind::Follower,
                2,
                2,
                Keywords::NONE,
                turn,
            ));
            p1.board.push(make_unit(
                102,
                2,
                CardKind::Follower,
                2,
                2,
                Keywords::NONE,
                0,
            ));

            player_mut(&mut game, Seat::Second).board.push(make_unit(
                201,
                11,
                CardKind::Follower,
                4,
                4,
                Keywords::NONE,
                0,
            ));

            assert_eq!(game.player(Seat::First).sep, 2);
            assert_eq!(game.player(Seat::First).ep, 2);

            game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();

            let p1_after = game.player(Seat::First);
            assert_eq!(p1_after.sep, 1);
            assert_eq!(p1_after.ep, 2);
            assert!(p1_after.evolved_this_turn);

            let u = &p1_after.board[0];
            assert_eq!(u.atk, 5);
            assert_eq!(u.life, 5);
            assert_eq!(u.max_life, 5);
            assert_eq!(u.evolution, Evolution::SuperEvolved);
            assert!(!u.keywords.contains(Keywords::RUSH));

            let legal = game.legal_actions(&db);
            assert!(legal.contains(&Action::Attack {
                attacker: 0,
                target: Target::Follower(0)
            }));
            assert!(!legal.contains(&Action::Attack {
                attacker: 0,
                target: Target::Leader
            }));
            assert!(!legal.contains(&Action::Evolve { unit: 1 }));
            assert!(!legal.contains(&Action::SuperEvolve { unit: 1 }));

            let opp_life_before = game.player(Seat::Second).life;
            game.step(
                &db,
                Action::Attack {
                    attacker: 0,
                    target: Target::Follower(0),
                },
            )
            .unwrap();

            let attacker = &game.player(Seat::First).board[0];
            assert_eq!(attacker.life, 5);

            assert!(game.player(Seat::Second).board.is_empty());
            assert_eq!(
                game.player(Seat::Second).tally.destroyed_followers,
                vec![CardId::new(11)]
            );
            assert_eq!(game.player(Seat::Second).cemetery, 1);
            assert_eq!(game.player(Seat::Second).life, opp_life_before - 1);
        }
    }

    // 進化済み・超進化済みのフォロワーは、もう一度進化・超進化できない [rule:evolve.no-re-evolve]。
    #[test]
    fn an_evolved_follower_cannot_evolve_again() {
        let db = db();
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        let p = player_mut(&mut game, Seat::First);
        p.turns_taken = 7;
        p.ep = 2;
        p.sep = 2;
        p.evolved_this_turn = false;
        let mut evolved = make_unit(600, 2, CardKind::Follower, 2, 2, Keywords::NONE, 0);
        evolved.evolution = Evolution::Evolved;
        let mut super_evolved = make_unit(601, 2, CardKind::Follower, 2, 2, Keywords::NONE, 0);
        super_evolved.evolution = Evolution::SuperEvolved;
        p.board = vec![evolved, super_evolved];
        let legal = game.legal_actions(&db);
        assert!(!legal.contains(&Action::Evolve { unit: 0 }));
        assert!(!legal.contains(&Action::SuperEvolve { unit: 0 }));
        assert!(!legal.contains(&Action::Evolve { unit: 1 }));
        assert!(!legal.contains(&Action::SuperEvolve { unit: 1 }));
    }

    // 能力を失ったフォロワーは、EP・SEPで進化しても【進化時】【超進化時】が働かない [rule:silence.no-evolve-triggers]。
    #[test]
    fn a_silenced_follower_does_not_work_evolve_or_super_evolve_triggers() {
        const SILENCED_EVOLVE: u32 = 125;
        let mut db = rules_db();
        db.insert(CardDef {
            id: CardId::new(SILENCED_EVOLVE),
            name: "evolve trigger test".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities: vec![
                Ability::new(
                    Trigger::Evolve,
                    Effect::Damage(EffectTarget::EnemyLeader, 2.into()),
                ),
                Ability::new(
                    Trigger::SuperEvolve,
                    Effect::Damage(EffectTarget::EnemyLeader, 3.into()),
                ),
            ],
            ..Default::default()
        });
        for (super_evolve, turns) in [(false, 5), (true, 7)] {
            let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
            let p = player_mut(&mut game, Seat::First);
            p.turns_taken = turns;
            p.pp = 5;
            p.max_pp = 5;
            p.ep = 2;
            p.sep = 2;
            p.hand = vec![make_hand_card(900, LOSE_ABILITIES)];
            p.board = vec![make_unit(
                600,
                SILENCED_EVOLVE,
                CardKind::Follower,
                1,
                1,
                Keywords::NONE,
                0,
            )];
            game.step(&db, Action::Play { hand: 0 }).unwrap();
            assert!(game.player(Seat::First).board[0].lost_all_abilities(&db));
            if super_evolve {
                game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
            } else {
                game.step(&db, Action::Evolve { unit: 0 }).unwrap();
            }
            assert_eq!(
                game.player(Seat::Second).life,
                20,
                "a silenced follower has no evolve triggers"
            );
        }
    }

    // 味方のフォロワーの進化に反応するクレストは、信仰の後、場のカードより先に働く [rule:evolve.ally-evolved-crest]。
    #[test]
    fn a_crest_watching_an_ally_evolution_works_between_faith_and_board() {
        const HAND_PING: u32 = 130;
        const FAITH_PING: u32 = 131;
        const CREST_PING: u32 = 132;
        const BOARD_PING: u32 = 133;
        let mut db = db();
        let evolve_watch = || {
            Watch::on(Event::Evolved {
                kind: EvolutionKind::Either,
                method: EvolutionMethod::Either,
            })
            .by(Actor::Ally)
            .kind(CardKind::Follower)
        };
        let follower = |id: u32, abilities: Vec<Ability>| CardDef {
            id: CardId::new(id),
            name: format!("evolve order test {id}"),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities,
            ..Default::default()
        };
        db.insert(follower(
            HAND_PING,
            vec![Ability::new(
                evolve_watch().at(Zone::HAND),
                Effect::Damage(EffectTarget::EnemyLeader, 1.into()),
            )],
        ));
        let mut faith_card = follower(
            FAITH_PING,
            vec![Ability::faith(
                evolve_watch(),
                Effect::Damage(EffectTarget::EnemyLeader, 2.into()),
            )],
        );
        faith_card.faith = Some(FaithDef {
            start: 0,
            gain: FaithGain::AllyEvolved,
        });
        db.insert(faith_card);
        db.insert(CardDef {
            id: CardId::new(CREST_PING),
            name: "crest ping".to_string(),
            kind: CardKind::Crest,
            abilities: vec![Ability::new(
                evolve_watch(),
                Effect::Damage(EffectTarget::EnemyLeader, 3.into()),
            )],
            ..Default::default()
        });
        db.insert(follower(
            BOARD_PING,
            vec![Ability::new(
                evolve_watch(),
                Effect::Damage(EffectTarget::EnemyLeader, 4.into()),
            )],
        ));
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        let me = player_mut(&mut game, Seat::First);
        me.turns_taken = 5;
        me.ep = 2;
        me.hand = vec![make_hand_card(700, HAND_PING)];
        me.board = vec![
            make_unit(600, BOARD_PING, CardKind::Follower, 1, 1, Keywords::NONE, 0),
            make_unit(601, 2, CardKind::Follower, 2, 2, Keywords::NONE, 0),
        ];
        me.leader_area.crests.push(Crest {
            id: test_id(800),
            card: CardId::new(CREST_PING),
            countdown: None,
            once_used: false,
            options_used: 0,
            seq_step: 0,
        });
        me.leader_area.faiths = vec![Faith {
            source: CardId::new(FAITH_PING),
            value: 0,
            granted: vec![Gained::Text(CardId::new(FAITH_PING), 0)],
        }];
        let moments = game
            .step_recording(&db, Action::Evolve { unit: 1 })
            .expect("the follower evolves");
        let fired: Vec<u32> = moments
            .iter()
            .filter_map(|moment| match moment.event {
                ViewEvent::AbilityFired { card, .. } => Some(card.raw()),
                _ => None,
            })
            .collect();
        assert_eq!(
            fired,
            vec![HAND_PING, FAITH_PING, CREST_PING, BOARD_PING],
            "hand, faith, crest, then board"
        );
        assert_eq!(game.player(Seat::Second).life, 10);
    }

    /// 場に出たターンの自分のフォロワー1体と、相手のフォロワー1体がいる、先攻が進化できるゲーム。
    fn game_with_followers(
        db: &CardDb,
        card: u32,
        atk: i32,
        life: i32,
        keywords: Keywords,
    ) -> Game {
        let mut game = build_game(db, [deck(1, 40), deck(1, 40)], 1);
        let turn = game.turn;
        let p1 = player_mut(&mut game, Seat::First);
        p1.turns_taken = 5;
        p1.ep = 2;
        p1.hand.clear();
        p1.board = vec![make_unit(
            101,
            card,
            CardKind::Follower,
            atk,
            life,
            keywords,
            turn,
        )];
        player_mut(&mut game, Seat::Second).board = vec![make_unit(
            201,
            2,
            CardKind::Follower,
            2,
            2,
            Keywords::NONE,
            0,
        )];
        game
    }

    /// 効果による進化・超進化は、EP・SEPを消費せず、1ターンに1回の進化の権利も使わない [rule:evolve.by-effect-free]。
    #[test]
    fn evolution_by_effect_spends_no_points_and_keeps_the_evolution_right() {
        const EFFECT_EVOLVE: u32 = 126;
        const EFFECT_SUPER_EVOLVE: u32 = 127;
        let mut db = rules_db();
        for (id, kind) in [
            (EFFECT_EVOLVE, EvolveKind::Evolve),
            (EFFECT_SUPER_EVOLVE, EvolveKind::SuperEvolve),
        ] {
            db.insert(CardDef {
                id: CardId::new(id),
                name: format!("effect evolution {id}"),
                kind: CardKind::Follower,
                cost: 1,
                atk: 1,
                life: 1,
                abilities: vec![Ability::new(
                    Trigger::Fanfare,
                    Effect::EvolveTargets(EffectTarget::This, kind),
                )],
                ..Default::default()
            });
        }
        for (id, expected) in [
            (EFFECT_EVOLVE, Evolution::Evolved),
            (EFFECT_SUPER_EVOLVE, Evolution::SuperEvolved),
        ] {
            let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
            let me = player_mut(&mut game, Seat::First);
            me.turns_taken = 7;
            me.pp = 5;
            me.max_pp = 5;
            me.ep = 2;
            me.sep = 2;
            me.hand = vec![make_hand_card(900, id)];
            me.board = vec![make_unit(
                600,
                2,
                CardKind::Follower,
                2,
                2,
                Keywords::NONE,
                0,
            )];
            game.step(&db, Action::Play { hand: 0 }).unwrap();
            let me = game.player(Seat::First);
            assert_eq!(me.board[1].evolution, expected);
            assert_eq!(
                (me.ep, me.sep),
                (2, 2),
                "effect evolution spends neither EP nor SEP"
            );
            assert!(
                !me.evolved_this_turn,
                "effect evolution does not use the once-per-turn right"
            );
            let legal = game.legal_actions(&db);
            assert!(legal.contains(&Action::Evolve { unit: 0 }));
            assert!(legal.contains(&Action::SuperEvolve { unit: 0 }));
        }
    }

    /// 印刷された【突進】は進化しても失わない [rule:evolve.bonus]。
    #[test]
    fn printed_rush_stays_after_evolution() {
        let db = db();
        let mut game = game_with_followers(&db, 5, 1, 3, Keywords::RUSH);
        game.step(&db, Action::Evolve { unit: 0 }).unwrap();
        let u = &game.player(Seat::First).board[0];
        assert_eq!(u.evolution, Evolution::Evolved);
        assert!(u.keywords.contains(Keywords::RUSH));
    }

    /// ターン終了までの【突進】は進化しても永続しない。ターン終了で切れ、進化の状態は残る。
    #[test]
    fn a_temporary_rush_expires_but_the_evolution_stays() {
        let db = rules_db();
        let mut game = game_with_followers(&db, 1, 1, 1, Keywords::NONE);
        player_mut(&mut game, Seat::First)
            .hand
            .push(make_hand_card(900, TEMP_RUSH));
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert!(
            game.player(Seat::First).board[0]
                .keywords
                .contains(Keywords::RUSH)
        );

        game.step(&db, Action::Evolve { unit: 0 }).unwrap();
        game.step(&db, Action::EndTurn).unwrap();

        let u = &game.player(Seat::First).board[0];
        assert_eq!(u.evolution, Evolution::Evolved);
        assert!(
            !u.keywords.contains(Keywords::RUSH),
            "the rush that lasts until the end of the turn is gone"
        );
    }

    /// 進化・超進化の後に能力すべてを失っても、同じターンにフォロワーを攻撃できる。攻撃権は【突進】のキーワードではない [rule:evolve.attack-kept]。
    #[test]
    fn losing_abilities_after_evolution_keeps_the_attack_right() {
        let db = rules_db();
        for super_evolve in [false, true] {
            let mut game = game_with_followers(&db, ABLED, 2, 2, Keywords::NONE);
            if super_evolve {
                let me = player_mut(&mut game, Seat::First);
                me.turns_taken = 7;
                me.sep = 2;
            }
            player_mut(&mut game, Seat::First)
                .hand
                .push(make_hand_card(901, LOSE_ABILITIES));
            if super_evolve {
                game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
            } else {
                game.step(&db, Action::Evolve { unit: 0 }).unwrap();
            }
            game.step(&db, Action::Play { hand: 0 }).unwrap();

            let u = &game.player(Seat::First).board[0];
            assert!(u.lost_all_abilities(&db));
            assert_eq!(
                u.evolution,
                if super_evolve {
                    Evolution::SuperEvolved
                } else {
                    Evolution::Evolved
                }
            );
            assert!(!u.keywords.contains(Keywords::RUSH));

            let legal = game.legal_actions(&db);
            assert!(legal.contains(&Action::Attack {
                attacker: 0,
                target: Target::Follower(0)
            }));
            assert!(!legal.contains(&Action::Attack {
                attacker: 0,
                target: Target::Leader
            }));
        }
    }

    /// 「能力すべてを失う」を受けても、+された攻撃力・体力、タイプ、超進化のルールによる能力は失わない [rule:silence.keeps-buffs]。
    #[test]
    fn losing_abilities_keeps_buffs_tribes_and_super_evolution_rules() {
        const BUFF_ALLY: u32 = 128;
        const HIT_AND_DESTROY_ALLY: u32 = 129;
        let spell = |id: u32, effect: Effect| CardDef {
            id: CardId::new(id),
            name: format!("test spell {id}"),
            kind: CardKind::Spell,
            cost: 0,
            abilities: vec![Ability::new(Trigger::Spell, effect)],
            ..Default::default()
        };
        let mut db = rules_db();
        db.insert(spell(
            BUFF_ALLY,
            Effect::Buff(EffectTarget::AllyFollowers, 2, 1),
        ));
        db.insert(spell(
            HIT_AND_DESTROY_ALLY,
            Effect::Seq(vec![
                Effect::Damage(EffectTarget::AllyFollowers, 3.into()),
                Effect::Destroy(EffectTarget::AllyFollowers),
            ]),
        ));
        let mut game = game_with_followers(&db, ABLED, 2, 2, Keywords::NONE);
        {
            let me = player_mut(&mut game, Seat::First);
            me.turns_taken = 7;
            me.sep = 2;
            me.pp = 10;
            me.max_pp = 10;
            me.board[0].tribes = me.board[0].tribes.union(Tribes::DEPARTED);
            me.hand = vec![
                make_hand_card(900, BUFF_ALLY),
                make_hand_card(901, LOSE_ABILITIES),
            ];
        }
        game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        {
            let u = &game.player(Seat::First).board[0];
            assert!(u.lost_all_abilities(&db));
            assert_eq!(
                (u.atk, u.life),
                (7, 6),
                "2/2 +3/+3 super evolution +2/+1 buff are kept"
            );
            assert!(
                u.tribes.matches(Tribes::DEPARTED),
                "the added tribe is kept"
            );
            assert_eq!(u.evolution, Evolution::SuperEvolved);
        }
        player_mut(&mut game, Seat::First).hand = vec![make_hand_card(902, HIT_AND_DESTROY_ALLY)];
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let u = game
            .player(Seat::First)
            .board
            .first()
            .expect("the super evolved follower is not destroyed by the ability");
        assert_eq!(u.card, CardId::new(ABLED));
        assert_eq!(
            u.life, 6,
            "the super evolved follower takes 0 damage from the ability"
        );
        game.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Follower(0),
            },
        )
        .unwrap();
        assert!(game.player(Seat::Second).board.is_empty());
        assert_eq!(
            game.player(Seat::Second).life,
            19,
            "super evolution's knockback still works"
        );
    }

    /// 攻撃できない能力は進化の攻撃権より優先する。
    #[test]
    fn cannot_attack_still_wins_over_the_evolution_attack_right() {
        let db = db();
        let mut game = game_with_followers(&db, 2, 2, 2, Keywords::CANNOT_ATTACK);
        game.step(&db, Action::Evolve { unit: 0 }).unwrap();
        assert_eq!(
            game.player(Seat::First).board[0].evolution,
            Evolution::Evolved
        );
        let legal = game.legal_actions(&db);
        assert!(
            !legal
                .iter()
                .any(|a| matches!(a, Action::Attack { attacker: 0, .. }))
        );
    }

    /// 進化の後に変身すると、変身先が【突進】【疾走】を持たない限り攻撃できない。
    #[test]
    fn transforming_after_evolution_loses_the_attack_right() {
        let db = rules_db();
        let mut game = game_with_followers(&db, 1, 1, 1, Keywords::NONE);
        player_mut(&mut game, Seat::First)
            .hand
            .push(make_hand_card(902, TRANSFORM));
        game.step(&db, Action::Evolve { unit: 0 }).unwrap();
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let u = &game.player(Seat::First).board[0];
        assert_eq!(u.card, CardId::new(11));
        assert_eq!(u.evolution, Evolution::None);
        let legal = game.legal_actions(&db);
        assert!(
            !legal
                .iter()
                .any(|a| matches!(a, Action::Attack { attacker: 0, .. }))
        );
    }
}

mod rulings {
    use crate::cards::rulings::*;

    use cardsim_core::{Action, Evolution, Keywords, Seat, Target as AttackTarget};

    // ----- 戦闘・キーワード ---------------------------------------------------------

    /// (card:10154120) のQ&A。
    /// 【攻撃時】で交戦相手を破壊した超進化の攻撃側も、相手のリーダーに1与える [rule:evolve.knockout-on-attack] [rule:evolve.super-knockout]。
    #[test]
    fn buttobi_also_when_the_attack_ability_destroys_the_engaged_follower() {
        let db = faq_db();
        let mut g = setup(&db, &[]);
        let mut att = unit(10, ATTACK_KILL, 3, 3);
        att.evolution = Evolution::SuperEvolved;
        player_mut(&mut g, Seat::First).board.push(att);
        player_mut(&mut g, Seat::Second)
            .board
            .push(unit(20, 11, 4, 4));
        g.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: AttackTarget::Follower(0),
            },
        )
        .unwrap();
        assert!(g.player(Seat::Second).board.is_empty());
        assert_eq!(g.player(Seat::Second).life, 19);
    }

    /// (card:10123110) ほかのQ&A：【バリア】を持つ超進化したフォロワーは、自分のターンにフォロワーを攻撃するとバリアを失う [rule:evolve.super-barrier]。
    #[test]
    fn super_evolved_attacker_still_spends_its_barrier() {
        let db = faq_db();
        let mut g = setup(&db, &[]);
        let mut att = unit(10, 11, 4, 4);
        att.evolution = Evolution::SuperEvolved;
        att.keyword_parts = cardsim_core::Timed::settled(Keywords::BARRIER);
        att.refresh_keywords();
        player_mut(&mut g, Seat::First).board.push(att);
        player_mut(&mut g, Seat::Second)
            .board
            .push(unit(20, 11, 2, 9));
        g.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: AttackTarget::Follower(0),
            },
        )
        .unwrap();
        let a = &g.player(Seat::First).board[0];
        assert!(!a.keywords.contains(Keywords::BARRIER));
        assert_eq!(a.life, 4);
    }
}

mod effect_steps {
    use crate::cards::effect_steps::*;

    use cardsim_core::{Action, Pick, Seat};

    // ----- 自分の場の別のフォロワーが超進化するたび ----------------------

    #[test]
    fn the_other_followers_super_evolution_buffs_it_and_piyura() {
        // 《カードQ&A:10252110》の場面。
        // 攻撃力は(card:10252110)が6、(card:10104110)が9、(card:10002110)が8になる。
        let db = effect_steps_db();
        let mut g = start(&db, &[1, 2, 3, 4]);
        my_unit(&mut g, 50, PIYURA, 2, 4);
        my_unit(&mut g, 51, OLIVIE, 4, 4);
        my_unit(&mut g, 52, ANRIETTE, 3, 3);
        let me = player_mut(&mut g, Seat::First);
        me.turns_taken = 7;
        me.sep = 2;
        g.turn = 7;
        g.step(&db, Action::SuperEvolve { unit: 1 })
            .expect("super evolve olivie");
        // 【超進化時】の選択：進化前の他のフォロワーから1枚を選ぶ（(card:10252110) も候補になる）。
        g.step(&db, Action::Choose(Pick::Ally(2)))
            .expect("choose annriette");
        let me = g.player(Seat::First);
        let atk = |i: usize| me.board[i].atk;
        assert_eq!(
            atk(0),
            6,
            "the watcher: 2 + 2 (first super evolution) + 2 (second)"
        );
        assert_eq!(atk(1), 9, "the first: 4 + 3 (super evolution) + 2");
        assert_eq!(atk(2), 8, "the second: 3 + 3 (super evolution) + 2");
    }

    #[test]
    fn piyura_does_not_react_to_its_own_super_evolution() {
        let db = effect_steps_db();
        let mut g = start(&db, &[1, 2, 3, 4]);
        my_unit(&mut g, 50, PIYURA, 2, 4);
        let me = player_mut(&mut g, Seat::First);
        me.turns_taken = 7;
        me.sep = 2;
        g.turn = 7;
        g.step(&db, Action::SuperEvolve { unit: 0 })
            .expect("super evolve itself");
        let u = &g.player(Seat::First).board[0];
        assert_eq!(
            (u.atk, u.life),
            (5, 7),
            "only its own super evolution (+3/+3)"
        );
    }
}

mod action_stage {
    use crate::common::*;
    use cardsim_core::effect::Event;
    use cardsim_core::effect::Target;
    use cardsim_core::{
        Ability, Action, Actor, CardDef, CardId, CardKind, Effect, EvolutionKind, EvolutionMethod,
        Keywords, Seat, Trigger, Watch,
    };

    const EVOLVER: u32 = 320;
    const EVOLVE_WATCHER: u32 = 321;

    /// 進化の能力で出したフォロワーは、その進化の段では働かない [rule:resolve.queue-order]。
    #[test]
    fn a_follower_summoned_by_the_evolve_ability_does_not_watch_that_evolution() {
        let mut db = db();
        db.insert(CardDef {
            id: CardId::new(EVOLVER),
            name: "evolver summoning a watcher".to_string(),
            kind: CardKind::Follower,
            cost: 2,
            atk: 2,
            life: 2,
            abilities: vec![Ability::new(
                Trigger::Evolve,
                Effect::Summon(CardId::new(EVOLVE_WATCHER), 1.into()),
            )],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(EVOLVE_WATCHER),
            name: "watcher of ally evolution".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 3,
            abilities: vec![Ability::new(
                Watch::on(Event::Evolved {
                    kind: EvolutionKind::Either,
                    method: EvolutionMethod::Either,
                })
                .by(Actor::Ally)
                .kind(CardKind::Follower),
                Effect::Damage(Target::EnemyLeader, 5.into()),
            )],
            ..Default::default()
        });
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        let me = player_mut(&mut game, Seat::First);
        me.turns_taken = 5;
        me.ep = 2;
        me.board = vec![make_unit(
            50,
            EVOLVER,
            CardKind::Follower,
            2,
            2,
            Keywords::NONE,
            0,
        )];
        game.step(&db, Action::Evolve { unit: 0 }).unwrap();
        assert_eq!(
            game.player(Seat::Second).life,
            20,
            "the summoned watcher did not react to the evolution that summoned it"
        );
        assert!(
            game.player(Seat::First)
                .board
                .iter()
                .any(|u| u.card == CardId::new(EVOLVE_WATCHER)),
            "the watcher entered"
        );
    }
}
