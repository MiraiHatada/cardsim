//! 順に働く能力の繰り返しと、未使用の能力に限る場合の打ち切り [rule:crest.sequential] [rule:amulet.sequential-end]。

use crate::common::*;
use cardsim_core::Seat;
use cardsim_core::effect::Target;

mod sequential_options {
    use super::*;
    use cardsim_core::effect::Event;
    use cardsim_core::{
        Ability, Action, CardDb, CardDef, CardId, CardKind, Crest, Effect, TurnSide, Watch,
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
        }
    }

    /// クレストの能力を順に働かせ、最後の選択肢の次は（1）へ戻る。
    #[test]
    fn a_crest_runs_its_options_in_order_and_returns_to_the_first() {
        let db = test_db();
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        player_mut(&mut game, Seat::First)
            .leader_area
            .crests
            .push(crest(SEQUENTIAL, None));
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
        game.step(&db, Action::EndTurn).unwrap();
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(
            game.player(Seat::Second).life,
            16,
            "the third time returns to the first option"
        );
        assert_eq!(
            game.player(Seat::First).leader_area.crests[0].options_used,
            0b01,
            "the bits start over and the first option is marked"
        );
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
    /// `InTurn` は解決する時点のビットから次の選択肢を選ぶ。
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
