//! 順に働く能力の繰り返しと、未使用の能力に限る場合の打ち切り [rule:crest.sequential] [rule:amulet.sequential-end]。

use crate::common::*;
use cardsim_core::Seat;
use cardsim_core::effect::Target;

/// `Game::option_progress` が返す次の選択肢の番号と、もう働かない選択肢の番号。
mod option_progress {
    use super::*;
    use cardsim_core::effect::Event;
    use cardsim_core::{
        Ability, Action, CardDb, CardDef, CardId, CardKind, Cond, Crest, Effect, Game, Held,
        InstanceId, Keywords, OptionProgress, OptionReveal, TurnSide, Watch,
    };

    const IN_TURN: u32 = 0;
    const NEXT_UNUSED: u32 = 1;
    const RANDOM_UNUSED: u32 = 2;
    const RANDOM_OPTIONS: u32 = 3;
    const NO_OPTIONS: u32 = 4;
    const NESTED: u32 = 5;

    /// カードの種類と能力の組み合わせごとに異なるカードIDを割り当てる。
    fn card_id(kind: CardKind, shape: u32) -> u32 {
        match kind {
            CardKind::Crest => 520 + shape,
            _ => 540 + shape,
        }
    }

    fn effect(shape: u32) -> Effect {
        let options = || {
            vec![
                Effect::Damage(Target::EnemyLeader, 1.into()),
                Effect::Damage(Target::EnemyLeader, 2.into()),
            ]
        };
        match shape {
            IN_TURN => Effect::InTurn(options()),
            NEXT_UNUSED => Effect::NextUnusedOption(options()),
            RANDOM_UNUSED => Effect::RandomUnusedOption(options()),
            RANDOM_OPTIONS => Effect::RandomOptions(OptionReveal::Both, 1, options()),
            NO_OPTIONS => Effect::Damage(Target::EnemyLeader, 1.into()),
            _ => Effect::OncePerTurn(Box::new(Effect::If(
                Cond::HandCountAtLeast(0),
                Box::new(Effect::InTurn(options())),
            ))),
        }
    }

    fn test_db() -> CardDb {
        let mut db = crate::common::db();
        for kind in [CardKind::Crest, CardKind::Follower] {
            for shape in IN_TURN..=NESTED {
                let id = card_id(kind, shape);
                db.insert(CardDef {
                    id: CardId::new(id),
                    name: format!("progress card {id}"),
                    kind,
                    cost: 0,
                    atk: i32::from(kind == CardKind::Follower),
                    life: i32::from(kind == CardKind::Follower) * 10,
                    abilities: vec![Ability::new(
                        Watch::on(Event::TurnEnd(TurnSide::Own)),
                        effect(shape),
                    )],
                    ..Default::default()
                });
            }
        }
        db
    }

    /// `seat` の場かリーダーエリアにカードを1枚置いた対局と、その個体ID。
    fn placed(db: &CardDb, seat: Seat, kind: CardKind, shape: u32) -> (Game, InstanceId) {
        let mut game = build_game(db, [deck(1, 40), deck(1, 40)], 1);
        let card = card_id(kind, shape);
        let id = test_id(70);
        let player = player_mut(&mut game, seat);
        if kind == CardKind::Crest {
            player.leader_area.crests.push(Crest {
                id,
                card: CardId::new(card),
                countdown: None,
                once_used: false,
                options_used: 0,
                seq_step: 0,
            });
        } else {
            player
                .board
                .push(make_unit_with_id(id, card, kind, 1, 10, Keywords::NONE, 0));
        }
        (game, id)
    }

    /// 自分のターン終了時の能力を1回働かせて、自分のターンに戻る。
    fn run_own_turn_end(db: &CardDb, game: &mut Game) {
        game.step(db, Action::EndTurn).unwrap();
        game.step(db, Action::EndTurn).unwrap();
    }

    /// 能力が働く前、1回働いた後、2回働いた後の進み具合。
    fn three_points(kind: CardKind, shape: u32) -> [Option<OptionProgress>; 3] {
        let db = test_db();
        let (mut game, id) = placed(&db, Seat::First, kind, shape);
        let before = game.option_progress(&db, id);
        run_own_turn_end(&db, &mut game);
        let middle = game.option_progress(&db, id);
        run_own_turn_end(&db, &mut game);
        [before, middle, game.option_progress(&db, id)]
    }

    fn progress(next: Option<u8>, spent: u8) -> Option<OptionProgress> {
        Some(OptionProgress { next, spent })
    }

    /// 順に働く選択肢は一巡すると先頭に戻るので、もう働かない番号は無い [rule:amulet.sequential-end] [rule:crest.sequential]。
    #[test]
    fn an_in_turn_ability_reports_the_next_option_and_spends_none() {
        for kind in [CardKind::Follower, CardKind::Crest] {
            assert_eq!(
                three_points(kind, IN_TURN),
                [
                    progress(Some(0), 0),
                    progress(Some(1), 0),
                    progress(Some(0), 0)
                ],
                "{kind:?}"
            );
        }
    }

    /// 未使用の選択肢が順に働く場合は、次の番号と使用済みの番号を返す。すべて働くと次の番号は無い [rule:mode.sequential-unused]。
    #[test]
    fn a_next_unused_ability_reports_the_next_and_the_used_options() {
        for kind in [CardKind::Follower, CardKind::Crest] {
            assert_eq!(
                three_points(kind, NEXT_UNUSED),
                [
                    progress(Some(0), 0),
                    progress(Some(1), 0b01),
                    progress(None, 0b11)
                ],
                "{kind:?}"
            );
        }
    }

    /// 未使用の選択肢からランダムに選ぶ場合は、働いた選択肢の番号だけを返す [rule:random.unused-option]。
    #[test]
    fn a_random_unused_ability_reports_only_the_used_options() {
        for kind in [CardKind::Follower, CardKind::Crest] {
            let db = test_db();
            let (mut game, id) = placed(&db, Seat::First, kind, RANDOM_UNUSED);
            assert_eq!(game.option_progress(&db, id), progress(None, 0), "{kind:?}");
            let before = game.player(Seat::Second).life;
            run_own_turn_end(&db, &mut game);
            // 与えたダメージが1なら（1）、2なら（2）が働いた。
            let used = 1u8 << (before - game.player(Seat::Second).life - 1);
            assert_eq!(
                game.option_progress(&db, id),
                progress(None, used),
                "{kind:?}"
            );
            run_own_turn_end(&db, &mut game);
            assert_eq!(
                game.option_progress(&db, id),
                progress(None, 0b11),
                "{kind:?}"
            );
        }
    }

    /// 毎回ランダムに選び直す能力にも選択肢の無い能力にも進み具合は無い。
    #[test]
    fn abilities_without_progress_report_nothing() {
        for kind in [CardKind::Follower, CardKind::Crest] {
            for shape in [RANDOM_OPTIONS, NO_OPTIONS] {
                assert_eq!(three_points(kind, shape), [None; 3], "{kind:?} {shape}");
            }
        }
    }

    /// 条件や「ターンに1回」の中の能力も見つける。
    #[test]
    fn a_nested_in_turn_ability_is_found() {
        for kind in [CardKind::Follower, CardKind::Crest] {
            assert_eq!(
                three_points(kind, NESTED),
                [
                    progress(Some(0), 0),
                    progress(Some(1), 0),
                    progress(Some(0), 0)
                ],
                "{kind:?}"
            );
        }
    }

    /// 相手の場のカードやクレストでも次の番号が分かる [rule:visible.random-option]。
    #[test]
    fn the_opponents_cards_report_the_same_progress() {
        let db = test_db();
        for kind in [CardKind::Follower, CardKind::Crest] {
            let (game, id) = placed(&db, Seat::Second, kind, NEXT_UNUSED);
            assert_eq!(
                game.option_progress(&db, id),
                progress(Some(0), 0),
                "{kind:?}"
            );
        }
    }

    /// カードが能力を失った場合も、指定した個体IDが場にもリーダーエリアにも無い場合も `None` を返す。
    #[test]
    fn a_unit_without_the_ability_and_a_missing_card_report_nothing() {
        let db = test_db();
        let (mut game, id) = placed(&db, Seat::First, CardKind::Follower, NEXT_UNUSED);
        run_own_turn_end(&db, &mut game);
        assert_eq!(game.option_progress(&db, id), progress(Some(1), 0b01));
        player_mut(&mut game, Seat::First).board[0].held = Held::NONE;
        assert_eq!(game.option_progress(&db, id), None);
        assert_eq!(game.option_progress(&db, test_id(71)), None);
    }
}

mod sequential_options {
    use super::*;
    use cardsim_core::effect::Event;
    use cardsim_core::{
        Ability, Action, CardDb, CardDef, CardId, CardKind, Crest, Effect, Game, TurnSide, Watch,
    };

    const SEQUENTIAL: u32 = 501;
    const START_SEQUENTIAL: u32 = 502;
    const NEXT_UNUSED: u32 = 503;
    const UNIT_SEQUENTIAL: u32 = 504;
    const UNIT_NEXT_UNUSED: u32 = 505;

    fn options(next_unused: bool) -> Effect {
        let options = vec![
            Effect::Damage(Target::EnemyLeader, 1.into()),
            Effect::Damage(Target::EnemyLeader, 2.into()),
        ];
        if next_unused {
            Effect::NextUnusedOption(options)
        } else {
            Effect::InTurn(options)
        }
    }

    fn test_db() -> CardDb {
        let mut db = crate::common::db();
        for (id, kind, trigger, next_unused) in [
            (
                SEQUENTIAL,
                CardKind::Crest,
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                false,
            ),
            (
                START_SEQUENTIAL,
                CardKind::Crest,
                Watch::on(Event::TurnStart(TurnSide::Own)),
                false,
            ),
            (
                NEXT_UNUSED,
                CardKind::Crest,
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                true,
            ),
            (
                UNIT_SEQUENTIAL,
                CardKind::Follower,
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                false,
            ),
            (
                UNIT_NEXT_UNUSED,
                CardKind::Follower,
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                true,
            ),
        ] {
            db.insert(CardDef {
                id: CardId::new(id),
                name: format!("sequential card {id}"),
                kind,
                cost: 0,
                atk: i32::from(kind == CardKind::Follower),
                life: i32::from(kind == CardKind::Follower) * 10,
                abilities: vec![Ability::new(trigger, options(next_unused))],
                ..Default::default()
            });
        }
        db
    }

    fn crest(card: u32, countdown: Option<u8>) -> Crest {
        Crest {
            id: test_id(1),
            card: CardId::new(card),
            countdown,
            once_used: false,
            options_used: 0,
            seq_step: 0,
        }
    }

    /// クレストの能力を順に働かせ、最後の選択肢の次は（1）へ戻る。
    /// 次の番号は `seq_step` にだけ記録する。一巡した直後のクレストは、まだ働いていないクレストと等しい。
    #[test]
    fn a_crest_runs_its_options_in_order_and_returns_to_the_first() {
        let db = test_db();
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        player_mut(&mut game, Seat::First)
            .leader_area
            .crests
            .push(crest(SEQUENTIAL, None));
        let state = |game: &Game| {
            let c = &game.player(Seat::First).leader_area.crests[0];
            (c.seq_step, c.options_used)
        };
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(game.player(Seat::Second).life, 19, "the first option");
        assert_eq!(state(&game), (1, 0));
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(
            game.player(Seat::Second).life,
            19,
            "the opponent's turn end"
        );
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(game.player(Seat::Second).life, 17, "the second option");
        assert_eq!(state(&game), (0, 0));
        assert_eq!(
            game.player(Seat::First).leader_area.crests[0],
            crest(SEQUENTIAL, None),
            "a crest that ran its last option equals a crest that has not run yet"
        );
        game.step(&db, Action::EndTurn).unwrap();
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(
            game.player(Seat::Second).life,
            16,
            "the third time returns to the first option"
        );
        assert_eq!(state(&game), (1, 0));
    }

    /// クレストの未使用の選択肢は順に働き、使い切ると何もしない。
    #[test]
    fn a_crest_stops_after_the_last_unused_option() {
        let db = test_db();
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        player_mut(&mut game, Seat::First)
            .leader_area
            .crests
            .push(crest(NEXT_UNUSED, None));
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(game.player(Seat::Second).life, 19, "the first option");
        game.step(&db, Action::EndTurn).unwrap();
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(game.player(Seat::Second).life, 17, "the second option");
        game.step(&db, Action::EndTurn).unwrap();
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(
            game.player(Seat::Second).life,
            17,
            "no option remains after the last"
        );
        assert_eq!(
            game.player(Seat::First).leader_area.crests[0].options_used,
            0b11
        );
    }

    /// ユニットの能力も順に働き、最後の選択肢の次は（1）へ戻る。
    #[test]
    fn a_unit_runs_its_options_in_order_and_returns_to_the_first() {
        let db = test_db();
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        let mut u = make_unit(
            60,
            UNIT_SEQUENTIAL,
            CardKind::Follower,
            1,
            10,
            cardsim_core::Keywords::NONE,
            0,
        );
        u.options_used = 0;
        player_mut(&mut game, Seat::First).board.push(u);
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(game.player(Seat::Second).life, 19, "the first option");
        game.step(&db, Action::EndTurn).unwrap();
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(game.player(Seat::Second).life, 17, "the second option");
        game.step(&db, Action::EndTurn).unwrap();
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(
            game.player(Seat::Second).life,
            16,
            "the third time returns to the first option"
        );
        assert_eq!(game.player(Seat::First).board[0].seq_step, 1);
    }

    /// ユニットも未使用の選択肢を使い切ると何もしない [rule:mode.sequential-unused]。
    #[test]
    fn a_unit_stops_after_the_last_unused_option() {
        let db = test_db();
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        let mut u = make_unit(
            61,
            UNIT_NEXT_UNUSED,
            CardKind::Follower,
            1,
            10,
            cardsim_core::Keywords::NONE,
            0,
        );
        u.options_used = 0;
        player_mut(&mut game, Seat::First).board.push(u);
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(game.player(Seat::Second).life, 19, "the first option");
        game.step(&db, Action::EndTurn).unwrap();
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(game.player(Seat::Second).life, 17, "the second option");
        game.step(&db, Action::EndTurn).unwrap();
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(
            game.player(Seat::Second).life,
            17,
            "no option remains after the last"
        );
        assert_eq!(game.player(Seat::First).board[0].options_used, 0b11);
    }

    /// ターン開始時のカウントダウンで0になって失われるターンにも、その開始時の能力は働く [rule:crest.countdown]。
    /// `InTurn` は解決時に `seq_step` が指す選択肢を働かせる。
    #[test]
    fn a_crest_lost_at_turn_start_still_runs_the_next_option() {
        let db = test_db();
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        player_mut(&mut game, Seat::First)
            .leader_area
            .crests
            .push(crest(START_SEQUENTIAL, Some(2)));
        // 1回目の自分のターン開始時：選択肢（1）で1ダメージを与えた後、カウントが2から1になる。
        game.step(&db, Action::EndTurn).unwrap();
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(game.player(Seat::Second).life, 19, "the first option");
        // 2回目の自分のターン開始時：選択肢（2）で2ダメージを与えた後、カウントが0になりクレストを失う。
        game.step(&db, Action::EndTurn).unwrap();
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(game.player(Seat::Second).life, 17, "the second option");
        assert!(game.player(Seat::First).leader_area.crests.is_empty());
    }
}
