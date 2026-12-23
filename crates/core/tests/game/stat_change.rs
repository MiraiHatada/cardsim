//! 攻撃力・体力が変わったとき [rule:stat-up.plus] ほか。

mod zone_moves {
    use crate::cards::zone_moves::*;

    use cardsim_core::{Action, Seat};

    #[test]
    fn stat_raised_fires_for_positive_buffs_and_evolution_only() {
        let db = stat_up_and_copy_db();
        for (spell, hits) in [(321, 1), (322, 1), (323, 0), (324, 1)] {
            let mut g = setup(&db, &[spell]);
            player_mut(&mut g, Seat::First).board = vec![unit(600, STAT_WATCH, 5)];
            play(&mut g, &db, 0);
            assert_eq!(20 - g.player(Seat::Second).life, hits, "spell {spell}");
        }
        let mut g = setup(&db, &[EVOLVE_ALL]);
        let me = player_mut(&mut g, Seat::First);
        me.turns_taken = 5;
        me.board = vec![unit(600, STAT_WATCH, 1), unit(601, STAT_WATCH, 1)];
        g.step(&db, Action::Evolve { unit: 0 }).unwrap();
        assert_eq!(g.player(Seat::Second).life, 19, "EP evolution");
        play(&mut g, &db, 0);
        assert_eq!(g.player(Seat::Second).life, 18, "evolution by effect");
    }

    // 1枚のフォロワーが「これが進化したとき」と「これの攻撃力か体力が場で+されたとき」の両方を持って進化したら、
    // 進化の+2/+2（超進化は+3/+3）で両方が同時に働き、「これが進化したとき」が先 [rule:stat-up.after-evolved]。
    #[test]
    fn evolve_and_stat_raised_triggers_work_with_the_evolve_trigger_first() {
        use cardsim_core::effect::{Event, Target};
        use cardsim_core::{Ability, CardDef, CardId, CardKind, Effect, Trigger, Watch};
        const BOTH: u32 = 340;
        let mut db = stat_up_and_copy_db();
        db.insert(CardDef {
            id: CardId::new(BOTH),
            name: "evolve and stat watch".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities: vec![
                Ability::new(
                    Trigger::Evolve,
                    Effect::Damage(Target::EnemyLeader, 2.into()),
                ),
                Ability::new(
                    Watch::on(Event::StatRaised),
                    Effect::Heal(Target::EnemyLeader, 1.into()),
                ),
            ],
            ..Default::default()
        });
        for (super_evolve, turns, expected) in [(false, 5, (3, 3)), (true, 7, (4, 4))] {
            let mut g = setup(&db, &[]);
            let me = player_mut(&mut g, Seat::First);
            me.turns_taken = turns;
            me.ep = 2;
            me.sep = 2;
            me.board = vec![unit(600, BOTH, 1)];
            if super_evolve {
                g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
            } else {
                g.step(&db, Action::Evolve { unit: 0 }).unwrap();
            }
            let u = &g.player(Seat::First).board[0];
            assert_eq!((u.atk, u.life), expected);
            assert_eq!(
                g.player(Seat::Second).life,
                19,
                "evolve damage 2, then stat-raised heal 1"
            );
        }
    }
}

mod watchers {
    use crate::cards::watchers::*;
    use cardsim_core::effect::Target;
    use cardsim_core::{Ability, Action, CardDef, CardId, CardKind, Effect, Seat, Trigger};

    // ----- 相手フォロワーの体力が場で下がったとき ------------------------

    #[test]
    fn an_enemy_life_lowered_heals_once_per_turn() {
        let db = watchers_db();
        let mut g = start(&db, &[SHRINK_ENEMY, SHRINK_ENEMY, NOTHING, NOTHING]);
        add_unit(&mut g, Seat::First, 50, KURURU, 1, 3);
        add_unit(&mut g, Seat::Second, 60, 11, 4, 4);
        add_unit(&mut g, Seat::Second, 61, 11, 4, 4);
        player_mut(&mut g, Seat::First).life = 15;
        g.step(&db, Action::Play { hand: 0 })
            .expect("lower both at once");
        assert_eq!(g.player(Seat::First).life, 16, "heals only once");
        assert_eq!(g.player(Seat::Second).board[0].life, 2);
        // 同じターンにもう一度下げても、「自分のターンごとに1回」なので増えない。
        g.step(&db, Action::Play { hand: 0 }).expect("lower again");
        assert_eq!(g.player(Seat::First).life, 16);
    }

    #[test]
    fn lowering_only_the_attack_does_not_heal() {
        // 文面は「体力が場で-されたとき」だけ（体力の低下でのみ働く） [rule:stat-down.life-only]。-2/-0と、ターン終了までの攻撃力-2では働かない。
        let db = watchers_db();
        let mut db2 = db.clone();
        for (id, effect) in [
            (830, Effect::Buff(Target::EnemyFollowers, -2, 0)),
            (831, Effect::BuffUntilEndOfTurn(Target::EnemyFollowers, -2)),
        ] {
            db2.insert(CardDef {
                id: CardId::new(id),
                name: format!("trigger test {id}"),
                kind: CardKind::Spell,
                cost: 1,
                abilities: vec![Ability::new(Trigger::Spell, effect)],
                ..Default::default()
            });
        }
        let mut g = start(&db2, &[830, 831, NOTHING, NOTHING]);
        add_unit(&mut g, Seat::First, 50, KURURU, 1, 3);
        add_unit(&mut g, Seat::Second, 60, 11, 4, 4);
        player_mut(&mut g, Seat::First).life = 15;
        g.step(&db2, Action::Play { hand: 0 }).expect("-2/-0");
        g.step(&db2, Action::Play { hand: 0 })
            .expect("attack -2 until the end of the turn");
        assert_eq!(g.player(Seat::Second).board[0].atk, 0);
        assert_eq!(
            g.player(Seat::First).life,
            15,
            "attack alone does not trigger it"
        );
    }

    /// 「nになる」で攻撃力・体力を下げても「-された」とは扱わない [rule:stat-down.set-not-minus]。
    #[test]
    fn setting_stats_lower_does_not_count_as_lowered() {
        const SET_ENEMY_STATS: u32 = 850;
        let mut db = watchers_db();
        db.insert(CardDef {
            id: CardId::new(SET_ENEMY_STATS),
            name: "set enemy stats".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![Ability::new(
                Trigger::Spell,
                Effect::SetStats {
                    target: Target::EnemyFollowers,
                    atk: Some(1.into()),
                    life: Some(1.into()),
                },
            )],
            ..Default::default()
        });
        let mut g = start(&db, &[SET_ENEMY_STATS, NOTHING, NOTHING, NOTHING]);
        add_unit(&mut g, Seat::First, 50, KURURU, 1, 3);
        add_unit(&mut g, Seat::Second, 60, 11, 4, 4);
        player_mut(&mut g, Seat::First).life = 15;
        g.step(&db, Action::Play { hand: 0 })
            .expect("set stats to 1/1");
        let enemy = &g.player(Seat::Second).board[0];
        assert_eq!((enemy.atk, enemy.life), (1, 1));
        assert_eq!(
            g.player(Seat::First).life,
            15,
            "setting the stats is not lowering them"
        );
    }

    #[test]
    fn lowering_an_own_follower_does_not_heal() {
        let db = watchers_db();
        let mut g = start(&db, &[SHRINK_ALLY, 1, 2, 3]);
        add_unit(&mut g, Seat::First, 50, KURURU, 1, 5);
        add_unit(&mut g, Seat::First, 51, 11, 4, 6);
        player_mut(&mut g, Seat::First).life = 15;
        g.step(&db, Action::Play { hand: 0 }).expect("lower own");
        assert_eq!(g.player(Seat::First).board[1].life, 4);
        assert_eq!(g.player(Seat::First).life, 15, "not an enemy follower");
    }
}

mod this_stats {
    use crate::common::*;
    use cardsim_core::effect::Target;
    use cardsim_core::{
        Ability, Action, CardDb, CardDef, CardId, CardKind, Cond, Effect, Seat, Trigger, Value,
    };

    const THIS_LIFE_X: u32 = 701;
    const LESS: u32 = 702;
    const GREATER: u32 = 703;
    const EQUAL: u32 = 704;
    const SET_BOTH: u32 = 705;
    const SET_ABOVE_MAX: u32 = 706;
    const SET_BELOW_MAX: u32 = 707;

    fn card(id: u32, atk: i32, life: i32, effect: Effect) -> CardDef {
        CardDef {
            id: CardId::new(id),
            name: format!("this stats {id}"),
            kind: CardKind::Follower,
            cost: 1,
            atk,
            life,
            abilities: vec![Ability::new(Trigger::Fanfare, effect)],
            ..Default::default()
        }
    }

    fn test_db() -> CardDb {
        let mut db = crate::common::db();
        db.insert(card(
            THIS_LIFE_X,
            2,
            5,
            Effect::BuffX(Target::This, Value::ThisLife, Value::Const(0)),
        ));
        db.insert(card(
            LESS,
            2,
            5,
            Effect::If(
                Cond::ThisAtkLessThanLife,
                Box::new(Effect::Buff(Target::This, 1, 1)),
            ),
        ));
        db.insert(card(
            GREATER,
            5,
            2,
            Effect::If(
                Cond::ThisAtkGreaterThanLife,
                Box::new(Effect::Buff(Target::This, 1, 1)),
            ),
        ));
        db.insert(card(
            EQUAL,
            3,
            3,
            Effect::Seq(vec![
                Effect::If(
                    Cond::ThisAtkLessThanLife,
                    Box::new(Effect::Buff(Target::This, 1, 1)),
                ),
                Effect::If(
                    Cond::ThisAtkGreaterThanLife,
                    Box::new(Effect::Buff(Target::This, 1, 1)),
                ),
            ]),
        ));
        db.insert(card(
            SET_BOTH,
            2,
            5,
            Effect::SetStats {
                target: Target::This,
                atk: Some(Value::ThisLife),
                life: Some(Value::ThisAtk),
            },
        ));
        db.insert(card(
            SET_ABOVE_MAX,
            2,
            5,
            Effect::SetStats {
                target: Target::This,
                atk: None,
                life: Some(Value::Const(7)),
            },
        ));
        db.insert(card(
            SET_BELOW_MAX,
            2,
            5,
            Effect::SetStats {
                target: Target::This,
                atk: None,
                life: Some(Value::Const(3)),
            },
        ));
        db
    }

    fn play_card(db: &CardDb, card: u32) -> cardsim_core::Game {
        let mut game = build_game(db, [deck(1, 40), deck(1, 40)], 1);
        let p = player_mut(&mut game, Seat::First);
        p.pp = 5;
        p.max_pp = 5;
        p.hand = vec![make_hand_card(50, card)];
        game.step(db, Action::Play { hand: 0 }).unwrap();
        game
    }

    #[test]
    fn this_life_is_the_current_life() {
        let db = test_db();
        let game = play_card(&db, THIS_LIFE_X);
        assert_eq!(
            (
                game.player(Seat::First).board[0].atk,
                game.player(Seat::First).board[0].life
            ),
            (7, 5)
        );
    }

    /// 攻撃力と体力を解決する時点の値で比べる [rule:cond.this-stats]。
    #[test]
    fn this_attack_is_less_than_this_life() {
        let db = test_db();
        let game = play_card(&db, LESS);
        assert_eq!(
            (
                game.player(Seat::First).board[0].atk,
                game.player(Seat::First).board[0].life
            ),
            (3, 6)
        );
    }

    #[test]
    fn this_attack_is_greater_than_this_life() {
        let db = test_db();
        let game = play_card(&db, GREATER);
        assert_eq!(
            (
                game.player(Seat::First).board[0].atk,
                game.player(Seat::First).board[0].life
            ),
            (6, 3)
        );
    }

    /// 等しいときはどちらの条件も満たさない [rule:cond.this-stats]。
    #[test]
    fn equal_attack_and_life_satisfy_neither_condition() {
        let db = test_db();
        let game = play_card(&db, EQUAL);
        assert_eq!(
            (
                game.player(Seat::First).board[0].atk,
                game.player(Seat::First).board[0].life
            ),
            (3, 3)
        );
    }

    #[test]
    fn set_stats_reads_this_life_and_this_attack() {
        let db = test_db();
        let game = play_card(&db, SET_BOTH);
        let u = &game.player(Seat::First).board[0];
        assert_eq!((u.atk, u.life, u.max_life), (5, 2, 2));
    }

    /// 体力が今の最大値より大きくなるときも、最大値は体力と同じ値になる [rule:stats.set-life]。
    #[test]
    fn set_stats_raises_the_max_life_when_the_life_is_above_it() {
        let db = test_db();
        let game = play_card(&db, SET_ABOVE_MAX);
        let u = &game.player(Seat::First).board[0];
        assert_eq!((u.life, u.max_life), (7, 7));
    }

    /// 体力が今の最大値より小さくなるときも、最大値は体力と同じ値になる [rule:stats.set-life]。
    #[test]
    fn set_stats_lowers_the_max_life_with_the_life() {
        let db = test_db();
        let game = play_card(&db, SET_BELOW_MAX);
        let u = &game.player(Seat::First).board[0];
        assert_eq!((u.life, u.max_life), (3, 3));
    }
}

/// 回復と強化が互いを誘発しても、回復がターンごとに1回なら止まる。
mod heal_and_raise_loop {
    use crate::cards::builders::*;
    use cardsim_core::effect::{Event, Target};
    use cardsim_core::{Ability, Effect, Seat, Watch};

    const GROWER: u32 = 590;
    const HEALER: u32 = 591;
    const HEAL: u32 = 592;

    #[test]
    fn the_loop_stops_after_the_limited_ability_works_once() {
        let db = db_with([
            follower(
                GROWER,
                1,
                1,
                vec![Ability::new(
                    Watch::on(Event::LeaderHealed),
                    Effect::Buff(Target::AllyFollowers, 1, 1),
                )],
            ),
            follower(
                HEALER,
                1,
                1,
                vec![Ability::new(
                    Watch::on(Event::StatRaised),
                    Effect::OncePerTurn(Box::new(Effect::Heal(Target::OwnLeader, 1.into()))),
                )],
            ),
            spell(HEAL, Effect::Heal(Target::OwnLeader, 1.into())),
        ]);
        let mut g = setup(&db, &[HEAL]);
        let me = player_mut(&mut g, Seat::First);
        me.life = 10;
        me.board = vec![unit(600, GROWER, 1, 1), unit(601, HEALER, 1, 1)];
        play(&mut g, &db, 0);
        let me = g.player(Seat::First);
        // スペルで1回復、強化に反応する能力でさらに1回復。どちらの回復でも+1/+1する。
        assert_eq!(me.life, 12, "the limited heal worked once");
        assert_eq!(me.board[0].atk, 3, "the raising ability worked twice");
        assert_eq!(me.board[1].atk, 3);
    }
}
