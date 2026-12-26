//! 戦闘 [rule:combat.triggers-first] ほか。

mod basic_rules {
    use crate::common::*;
    use cardsim_core::{Action, CardId, CardKind, Keywords, Seat, Target};

    // 召喚酔い：このターンにプレイしたふつうのフォロワーは攻撃できない。
    // 【疾走】はリーダーにもフォロワーにも攻撃でき、【突進】はフォロワーには攻撃できるがリーダーにはできない。
    #[test]
    fn summoning_sickness_storm_and_rush() {
        let db = db();
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);

        player_mut(&mut game, Seat::Second).board.push(make_unit(
            200,
            2,
            CardKind::Follower,
            2,
            2,
            Keywords::NONE,
            0,
        ));

        let turn = game.turn;
        let p1 = player_mut(&mut game, Seat::First);
        p1.board.clear();
        p1.board.push(make_unit(
            101,
            1,
            CardKind::Follower,
            1,
            1,
            Keywords::NONE,
            turn,
        ));
        p1.board.push(make_unit(
            102,
            4,
            CardKind::Follower,
            2,
            1,
            Keywords::STORM,
            turn,
        ));
        p1.board.push(make_unit(
            103,
            5,
            CardKind::Follower,
            1,
            3,
            Keywords::RUSH,
            turn,
        ));
        p1.board.push(make_unit(
            104,
            1,
            CardKind::Follower,
            1,
            1,
            Keywords::NONE,
            turn - 1,
        ));

        let legal = game.legal_actions(&db);

        assert!(!legal.contains(&Action::Attack {
            attacker: 0,
            target: Target::Leader
        }));
        assert!(!legal.contains(&Action::Attack {
            attacker: 0,
            target: Target::Follower(0)
        }));

        assert!(legal.contains(&Action::Attack {
            attacker: 1,
            target: Target::Leader
        }));
        assert!(legal.contains(&Action::Attack {
            attacker: 1,
            target: Target::Follower(0)
        }));

        assert!(!legal.contains(&Action::Attack {
            attacker: 2,
            target: Target::Leader
        }));
        assert!(legal.contains(&Action::Attack {
            attacker: 2,
            target: Target::Follower(0)
        }));

        assert!(legal.contains(&Action::Attack {
            attacker: 3,
            target: Target::Leader
        }));
        assert!(legal.contains(&Action::Attack {
            attacker: 3,
            target: Target::Follower(0)
        }));
    }

    // 戦闘：ダメージは同時。2/2どうしは両方死んで墓場に行く [rule:combat.simultaneous]。
    #[test]
    fn combat_simultaneous_damage() {
        let db = db();
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);

        player_mut(&mut game, Seat::First).board.push(make_unit(
            101,
            2,
            CardKind::Follower,
            2,
            2,
            Keywords::NONE,
            0,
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

        game.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Follower(0),
            },
        )
        .unwrap();

        assert!(game.player(Seat::First).board.is_empty());
        assert!(game.player(Seat::Second).board.is_empty());
        assert_eq!(
            game.player(Seat::First).tally.destroyed_followers,
            vec![CardId::new(2)]
        );
        assert_eq!(
            game.player(Seat::Second).tally.destroyed_followers,
            vec![CardId::new(2)]
        );
        assert_eq!(game.player(Seat::First).cemetery, 1);
        assert_eq!(game.player(Seat::Second).cemetery, 1);
    }
}

mod ordering {
    use crate::common::*;
    use cardsim_core::effect::Event;
    use cardsim_core::effect::Target as EffectTarget;
    use cardsim_core::{
        Ability, Action, Actor, AttackTargetKind, CardDb, CardDef, CardId, CardKind, Crest, Effect,
        Game, Keywords, Moment, Seat, Target, Tribes, Trigger, ViewEvent, Watch,
    };

    const ATTACKER: u32 = 920;
    const DEFENDER: u32 = 921;
    const OWN_CREST: u32 = 922;
    const OPPONENT_CREST: u32 = 923;

    // 攻撃するフォロワーの【攻撃時】と【交戦時】に加え、防御側の【交戦時】とクレストも同じ攻撃で働かせる。
    // 4つを1回の攻撃でそろえる実在のカードの組は探さず、テスト用のカードで作る。
    fn order_db() -> CardDb {
        let mut db = db();
        db.insert(CardDef {
            id: CardId::new(ATTACKER),
            name: "attacker with strike and clash".to_string(),
            kind: CardKind::Follower,
            cost: 2,
            atk: 2,
            life: 5,
            keywords: Keywords::STORM,
            abilities: vec![
                Ability::new(
                    Trigger::strike(),
                    Effect::Damage(EffectTarget::EnemyLeader, 1.into()),
                ),
                Ability::new(
                    Trigger::clash(),
                    Effect::Heal(EffectTarget::OwnLeader, 2.into()),
                ),
            ],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(DEFENDER),
            name: "defender with clash".to_string(),
            kind: CardKind::Follower,
            cost: 2,
            atk: 1,
            life: 5,
            abilities: vec![Ability::new(
                Trigger::clash(),
                Effect::Damage(EffectTarget::EnemyLeader, 3.into()),
            )],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(OWN_CREST),
            name: "own attack watcher".to_string(),
            kind: CardKind::Crest,
            abilities: vec![Ability::new(
                Watch::on(Event::Attacked {
                    target: AttackTargetKind::Either,
                })
                .by(Actor::Ally)
                .kind(CardKind::Follower)
                .tribe(Tribes::NONE),
                Effect::Damage(EffectTarget::EnemyLeader, 4.into()),
            )],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(OPPONENT_CREST),
            name: "opponent attack watcher".to_string(),
            kind: CardKind::Crest,
            abilities: vec![Ability::new(
                Watch::on(Event::Attacked {
                    target: AttackTargetKind::Leader,
                })
                .by(Actor::Enemy)
                .kind(CardKind::Follower)
                .keyword(Keywords::STORM),
                Effect::Damage(EffectTarget::EnemyLeader, 5.into()),
            )],
            ..Default::default()
        });
        db
    }

    fn crest(id: u32, card: u32) -> Crest {
        Crest {
            id: test_id(id),
            card: CardId::new(card),
            countdown: None,
            once_used: false,
            options_used: 0,
            seq_step: 0,
        }
    }

    fn seat_name(seat: Seat) -> &'static str {
        match seat {
            Seat::First => "First",
            Seat::Second => "Second",
        }
    }

    fn labels(moments: &[Moment]) -> Vec<String> {
        moments
            .iter()
            .filter_map(|moment| match moment.event {
                ViewEvent::AbilityFired { seat, card, .. } => {
                    Some(format!("fired {} {}", seat_name(seat), card.raw()))
                }
                ViewEvent::LeaderDamaged { seat, amount } => {
                    Some(format!("leader damaged {} {amount}", seat_name(seat)))
                }
                ViewEvent::LeaderHealed { seat, amount } => {
                    Some(format!("leader healed {} {amount}", seat_name(seat)))
                }
                _ => None,
            })
            .collect()
    }

    fn game(db: &CardDb, with_defender: bool) -> Game {
        let mut g = build_game(db, [deck(1, 40), deck(1, 40)], 1);
        let first = player_mut(&mut g, Seat::First);
        first.life = 10;
        first.board = vec![make_unit(
            600,
            ATTACKER,
            CardKind::Follower,
            2,
            5,
            Keywords::STORM,
            0,
        )];
        first.leader_area.crests = vec![crest(610, OWN_CREST)];
        let second = player_mut(&mut g, Seat::Second);
        if with_defender {
            second.board = vec![make_unit(
                700,
                DEFENDER,
                CardKind::Follower,
                1,
                5,
                Keywords::NONE,
                0,
            )];
        }
        second.leader_area.crests = vec![crest(710, OPPONENT_CREST)];
        g
    }

    /// 攻撃した本人の【攻撃時】→攻撃側の【交戦時】→防御側の【交戦時】→自分のクレストの見張りの順。
    /// 攻撃側の【交戦時】は防御側より先に働く [rule:combat.clash-order]。
    /// 攻撃したフォロワーの【攻撃時】は自分の見張りより先に働く [rule:crest.attack-order]。
    #[test]
    fn an_attack_runs_strike_then_both_clashes_then_the_own_crest() {
        let db = order_db();
        let mut g = game(&db, true);
        let moments = g
            .step_recording(
                &db,
                Action::Attack {
                    attacker: 0,
                    target: Target::Follower(0),
                },
            )
            .expect("the attack succeeds");
        assert_eq!(
            labels(&moments),
            vec![
                format!("fired First {ATTACKER}"),
                "leader damaged Second 1".to_string(),
                format!("fired First {ATTACKER}"),
                "leader healed First 2".to_string(),
                format!("fired Second {DEFENDER}"),
                "leader damaged First 3".to_string(),
                format!("fired First {OWN_CREST}"),
                "leader damaged Second 4".to_string(),
            ]
        );
    }

    /// リーダーへの攻撃では、攻撃したフォロワーの【攻撃時】が見張りより先に働く [rule:resolve.subject-first] [rule:crest.attack-order]。
    /// クレストの見張りは攻撃側、守る側の順。攻撃側は常にターンプレイヤー [rule:resolve.side-order]。
    #[test]
    fn a_leader_attack_runs_strike_then_the_own_crest_then_the_opponent_crest() {
        let db = order_db();
        let mut g = game(&db, false);
        let moments = g
            .step_recording(
                &db,
                Action::Attack {
                    attacker: 0,
                    target: Target::Leader,
                },
            )
            .expect("the attack succeeds");
        assert_eq!(
            labels(&moments),
            vec![
                format!("fired First {ATTACKER}"),
                "leader damaged Second 1".to_string(),
                format!("fired First {OWN_CREST}"),
                "leader damaged Second 4".to_string(),
                format!("fired Second {OPPONENT_CREST}"),
                "leader damaged First 5".to_string(),
                "leader damaged Second 2".to_string(),
            ]
        );
    }
}

mod artifacts_and_puppets {
    use crate::cards::artifacts_and_puppets::*;

    use cardsim_core::{CardId, Seat};

    /// 【交戦時】は攻撃するときも攻撃されるときも、戦闘ダメージを与え合う前に働く [rule:combat.clash]。
    #[test]
    fn clash_hits_before_combat_and_needs_a_living_source() {
        let db = portal_db();
        // ふつうの2/6が交戦時を持つフォロワーを攻撃する：先に交戦時の3が入り、次に戦闘で2ずつ。
        let mut g = setup(&db, &[]);
        player_mut(&mut g, Seat::First).board = vec![unit(600, 2, 2, 6)];
        player_mut(&mut g, Seat::Second).board = vec![unit(700, CLASHER, 2, 5)];
        attack_follower(&mut g, &db);
        assert_eq!(g.player(Seat::First).board[0].life, 1);
        assert_eq!(g.player(Seat::Second).board[0].life, 3);

        // こうして死んだフォロワーは破壊されたものとして記録される。
        let mut g = setup(&db, &[]);
        player_mut(&mut g, Seat::First).board = vec![unit(600, 2, 2, 3)];
        player_mut(&mut g, Seat::Second).board = vec![unit(700, CLASHER, 2, 5)];
        attack_follower(&mut g, &db);
        assert!(
            g.player(Seat::First).board.is_empty(),
            "the clash killed it before combat"
        );
        assert_eq!(g.player(Seat::Second).board[0].life, 5);
        assert_eq!(
            g.player(Seat::First).tally.destroyed_followers,
            vec![CardId::new(2)]
        );

        // 攻撃した側の【攻撃時】が先に交戦時を持つフォロワーを倒す：交戦も戦闘も無い [rule:combat.clash-order]。
        let mut g = setup(&db, &[]);
        player_mut(&mut g, Seat::First).board = vec![unit(600, ATTACKER, 1, 5)];
        player_mut(&mut g, Seat::Second).board = vec![unit(700, CLASHER, 2, 5)];
        attack_follower(&mut g, &db);
        assert_eq!(g.player(Seat::First).board[0].life, 5);
        assert!(g.player(Seat::Second).board.is_empty());
    }
}

mod rulings {
    use crate::cards::rulings::*;

    use cardsim_core::{Action, CardId, Evolution, Outcome, Phase, Seat, Target, ViewEvent};

    /// 超進化した(card:10154120) の【攻撃時】を再現する [rule:evolve.knockout-on-attack] [rule:combat.attack-counts]。
    /// 記録は交戦相手の破壊 → ぶっとびの1ダメージ → 【ラストワード】の順。ぶっとびは1回だけ [rule:evolve.knockout-timing]。
    #[test]
    fn attack_ability_destruction_knocks_back_before_the_last_word() {
        let db = faq_db();
        let mut g = setup(&db, &[]);
        let mut att = unit(10, ATTACK_KILL, 3, 3);
        att.evolution = Evolution::SuperEvolved;
        player_mut(&mut g, Seat::First).board.push(att);
        let defender = unit(20, LW_HEAL, 1, 2);
        let defender_id = defender.id;
        player_mut(&mut g, Seat::Second).board.push(defender);
        player_mut(&mut g, Seat::Second).life = 10;
        let moments = g
            .step_recording(
                &db,
                Action::Attack {
                    attacker: 0,
                    target: Target::Follower(0),
                },
            )
            .expect("the attack succeeds");
        let events: Vec<ViewEvent> = moments.iter().map(|moment| moment.event).collect();
        let find = |predicate: &dyn Fn(&ViewEvent) -> bool| {
            events
                .iter()
                .position(predicate)
                .expect("the event is recorded")
        };
        let destroyed = find(
            &|event| matches!(*event, ViewEvent::Destroyed { unit, .. } if unit == defender_id),
        );
        let knockback = events
            .iter()
            .position(|event| {
                matches!(
                    *event,
                    ViewEvent::LeaderDamaged {
                        seat: Seat::Second,
                        amount: 1
                    }
                )
            })
            .expect("the knockback is recorded");
        let fired = find(&|event| {
            matches!(
                *event,
                ViewEvent::AbilityFired { source: Some(id), card, .. }
                    if id == defender_id && card == CardId::new(LW_HEAL)
            )
        });
        let healed = find(&|event| {
            matches!(
                *event,
                ViewEvent::LeaderHealed {
                    seat: Seat::Second,
                    amount: 2
                }
            )
        });
        assert!(destroyed < knockback);
        assert!(knockback < fired);
        assert!(fired < healed);
        assert_eq!(
            events
                .iter()
                .filter(|event| matches!(**event, ViewEvent::LeaderDamaged { .. }))
                .count(),
            1,
            "the knockback damages the leader once"
        );
        assert_eq!(g.player(Seat::Second).life, 11, "10 - 1 + 2");
        assert!(g.player(Seat::Second).board.is_empty());
        assert_eq!(
            g.player(Seat::First).board[0].attacks,
            1,
            "the attack counts even though no combat happened"
        );
    }

    /// 超進化した(card:10154120) の【攻撃時】で(card:90054120) と同じ回復能力を持つ交戦相手を破壊する。
    /// 相手リーダーの体力は1。ぶっとびで決着し、【ラストワード】による回復は起きない [rule:evolve.knockout-timing] [rule:zones.leader-zero]。
    #[test]
    fn attack_ability_knockback_wins_before_the_last_word_heals() {
        let db = faq_db();
        let mut g = setup(&db, &[]);
        let mut att = unit(10, ATTACK_KILL, 3, 3);
        att.evolution = Evolution::SuperEvolved;
        player_mut(&mut g, Seat::First).board.push(att);
        player_mut(&mut g, Seat::Second)
            .board
            .push(unit(20, LW_HEAL, 1, 2));
        player_mut(&mut g, Seat::Second).life = 1;
        g.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Follower(0),
            },
        )
        .expect("the attack succeeds");
        assert_eq!(g.phase, Phase::Over(Outcome::Win(Seat::First)));
        assert_eq!(g.player(Seat::Second).life, 0);
    }

    /// 超進化したフォロワーが通常の戦闘で交戦相手を破壊したときの記録を確かめる。
    /// 破壊 → ぶっとびの1ダメージ → 【ラストワード】の順。ぶっとびは1回だけ [rule:evolve.knockout-timing]。
    #[test]
    fn combat_destruction_knocks_back_before_the_last_word() {
        let db = faq_db();
        let mut g = setup(&db, &[]);
        let mut att = unit(10, 11, 4, 4);
        att.evolution = Evolution::SuperEvolved;
        player_mut(&mut g, Seat::First).board.push(att);
        let defender = unit(20, LW_HEAL, 1, 2);
        let defender_id = defender.id;
        player_mut(&mut g, Seat::Second).board.push(defender);
        player_mut(&mut g, Seat::Second).life = 10;
        let moments = g
            .step_recording(
                &db,
                Action::Attack {
                    attacker: 0,
                    target: Target::Follower(0),
                },
            )
            .expect("the attack succeeds");
        let events: Vec<ViewEvent> = moments.iter().map(|moment| moment.event).collect();
        let find = |predicate: &dyn Fn(&ViewEvent) -> bool| {
            events
                .iter()
                .position(predicate)
                .expect("the event is recorded")
        };
        let destroyed = find(
            &|event| matches!(*event, ViewEvent::Destroyed { unit, .. } if unit == defender_id),
        );
        let knockback = events
            .iter()
            .position(|event| {
                matches!(
                    *event,
                    ViewEvent::LeaderDamaged {
                        seat: Seat::Second,
                        amount: 1
                    }
                )
            })
            .expect("the knockback is recorded");
        let fired = find(&|event| {
            matches!(
                *event,
                ViewEvent::AbilityFired { source: Some(id), card, .. }
                    if id == defender_id && card == CardId::new(LW_HEAL)
            )
        });
        let healed = find(&|event| {
            matches!(
                *event,
                ViewEvent::LeaderHealed {
                    seat: Seat::Second,
                    amount: 2
                }
            )
        });
        assert!(destroyed < knockback);
        assert!(knockback < fired);
        assert!(fired < healed);
        assert_eq!(
            events
                .iter()
                .filter(|event| matches!(**event, ViewEvent::LeaderDamaged { .. }))
                .count(),
            1,
            "the knockback damages the leader once"
        );
        assert_eq!(g.player(Seat::Second).life, 11, "10 - 1 + 2");
        assert!(g.player(Seat::Second).board.is_empty());
    }
}

mod zero_attack {
    use crate::common::*;
    use cardsim_core::effect::Target as EffectTarget;
    use cardsim_core::{
        Ability, Action, CardDb, CardDef, CardId, CardKind, Effect, Keywords, LeaderMarks, Seat,
        Target, Timed, Trigger,
    };

    const ZERO_ATTACKER: u32 = 930;
    const DEFENDER: u32 = 931;

    fn zero_attack_db() -> CardDb {
        let mut db = db();
        db.insert(CardDef {
            id: CardId::new(ZERO_ATTACKER),
            name: "zero attack with strike and clash".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 0,
            life: 3,
            abilities: vec![
                Ability::new(
                    Trigger::strike(),
                    Effect::Heal(EffectTarget::OwnLeader, 2.into()),
                ),
                Ability::new(
                    Trigger::clash(),
                    Effect::Heal(EffectTarget::OwnLeader, 1.into()),
                ),
            ],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(DEFENDER),
            name: "defender with barrier".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 5,
            keywords: Keywords::BARRIER,
            ..Default::default()
        });
        db
    }

    /// 攻撃力0でも攻撃でき、攻撃時・交戦時の能力が働き、バリアもはがす [rule:stats.zero-attack]。
    #[test]
    fn a_zero_attack_follower_attacks_triggers_its_abilities_and_removes_barriers() {
        let db = zero_attack_db();
        // リーダーのバリア。
        let mut g = build_game(&db, [deck(1, 30), deck(1, 30)], 1);
        player_mut(&mut g, Seat::First).life = 10;
        player_mut(&mut g, Seat::First).board = vec![make_unit(
            600,
            ZERO_ATTACKER,
            CardKind::Follower,
            0,
            3,
            Keywords::NONE,
            0,
        )];
        player_mut(&mut g, Seat::Second).leader_marks = Timed::settled(LeaderMarks::BARRIER);
        g.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Leader,
            },
        )
        .unwrap();
        assert_eq!(g.player(Seat::Second).life, 20, "0 damage to the leader");
        assert!(
            !g.player(Seat::Second)
                .leader_marks
                .current(LeaderMarks::NONE)
                .contains(LeaderMarks::BARRIER),
            "0 damage removes the leader's barrier"
        );
        assert_eq!(g.player(Seat::First).life, 12, "the strike ability worked");

        // フォロワーのバリアと交戦時。
        let mut g = build_game(&db, [deck(1, 30), deck(1, 30)], 1);
        player_mut(&mut g, Seat::First).life = 10;
        player_mut(&mut g, Seat::First).board = vec![make_unit(
            600,
            ZERO_ATTACKER,
            CardKind::Follower,
            0,
            3,
            Keywords::NONE,
            0,
        )];
        player_mut(&mut g, Seat::Second).board = vec![make_unit(
            700,
            DEFENDER,
            CardKind::Follower,
            1,
            5,
            Keywords::BARRIER,
            0,
        )];
        g.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Follower(0),
            },
        )
        .unwrap();
        let defender = &g.player(Seat::Second).board[0];
        assert_eq!(defender.life, 5, "0 damage to the follower");
        assert!(
            !defender.keywords.contains(Keywords::BARRIER),
            "0 damage removes the follower's barrier"
        );
        assert_eq!(
            g.player(Seat::First).life,
            13,
            "both strike and clash worked: 10 + 2 + 1"
        );
    }
}

mod attacked_last_turn {
    use crate::common::*;
    use cardsim_core::effect::Target as EffectTarget;
    use cardsim_core::{
        Ability, Action, CardDef, CardId, CardKind, Effect, Keywords, Seat, Target, Trigger,
    };

    const SELF_DESTRUCTING_ATTACKER: u32 = 940;

    /// 攻撃を宣言した時点で数えるので、攻撃時の能力で戦闘が起きなくても前のターンのリーダー攻撃として残る [rule:combat.attacked-last-turn]。
    #[test]
    fn declaring_a_leader_attack_counts_even_if_the_attack_ability_ends_the_fight() {
        let mut db = db();
        db.insert(CardDef {
            id: CardId::new(SELF_DESTRUCTING_ATTACKER),
            name: "self destructing attacker".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            keywords: Keywords::STORM,
            abilities: vec![Ability::new(
                Trigger::strike(),
                Effect::Destroy(EffectTarget::This),
            )],
            ..Default::default()
        });
        let mut g = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        player_mut(&mut g, Seat::First).board = vec![make_unit(
            600,
            SELF_DESTRUCTING_ATTACKER,
            CardKind::Follower,
            1,
            1,
            Keywords::STORM,
            0,
        )];
        g.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Leader,
            },
        )
        .expect("the attack is declared");
        assert!(
            g.player(Seat::First).board.is_empty(),
            "the strike ability destroyed it"
        );
        assert_eq!(g.player(Seat::Second).life, 20, "no combat damage");
        g.step(&db, Action::EndTurn).unwrap();
        g.step(&db, Action::EndTurn).unwrap();
        assert!(g.player(Seat::First).tally.attacked_leader_last_turn);
    }
}
