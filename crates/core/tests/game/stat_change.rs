//! 攻撃力・体力が変わったとき [rule:stat-up.evolve] ほか。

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
