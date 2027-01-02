//! ターンの開始と終了 [rule:turn-end.settled] ほか。

mod rulings {
    use crate::cards::rulings::*;

    use cardsim_core::effect::Target;

    use cardsim_core::effect::Event;
    use cardsim_core::{
        Ability, Action, CardDef, CardId, CardKind, Effect, Evolution, Seat, TurnSide, Watch,
    };

    // ----- 処理の順番・タイミング ---------------------------------------------------

    /// ターン終了時の能力が働くかは、ターン終了を押した時点で決まる。
    /// ターン終了時の処理の間に進化しても「これが進化後なら」は成り立たない [rule:turn-end.settled]。
    #[test]
    fn turn_end_conditions_are_decided_when_the_turn_ends() {
        let db = faq_db();
        let mut g = setup(&db, &[]);
        let me = player_mut(&mut g, Seat::First);
        me.board.push(unit(10, END_EVOLVE_ALL, 1, 1));
        me.board.push(unit(11, END_IF_EVOLVED, 1, 1));
        g.step(&db, Action::EndTurn).unwrap();
        assert_eq!(g.player(Seat::First).board[1].evolution, Evolution::Evolved);
        assert_eq!(g.player(Seat::Second).life, 20);
    }

    /// 逆に、ターン終了を押した時点で成り立っていた条件は、決まったまま。
    #[test]
    fn turn_end_condition_that_held_stays_decided() {
        let db = faq_db();
        let mut g = setup(&db, &[]);
        let mut u = unit(11, END_IF_EVOLVED, 1, 1);
        u.evolution = Evolution::Evolved;
        player_mut(&mut g, Seat::First).board.push(u);
        g.step(&db, Action::EndTurn).unwrap();
        assert_eq!(g.player(Seat::Second).life, 18);
    }

    /// ターン終了時の能力のすべての条件は、ターン終了を押した時点で決まる。
    /// 「…ではなく」の値（`Value::If`）も同じ時点で決まる。
    #[test]
    fn turn_end_value_conditions_are_decided_when_the_turn_ends() {
        let db = faq_db();
        let mut g = setup(&db, &[]);
        let me = player_mut(&mut g, Seat::First);
        me.board.push(unit(10, END_EVOLVE_ALL, 1, 1));
        me.board.push(unit(11, END_VALUE_IF_EVOLVED, 1, 1));
        g.step(&db, Action::EndTurn).unwrap();
        assert_eq!(g.player(Seat::First).board[1].evolution, Evolution::Evolved);
        assert_eq!(g.player(Seat::Second).life, 20);
    }

    /// 能力の後の段の条件も、ターン終了を押した時点で決まる（「その後」が無い場合）。
    /// スペルを引いても「手札にスペルがあるなら」は成り立たない。
    #[test]
    fn turn_end_conditions_after_a_step_are_decided_when_the_turn_ends() {
        let db = faq_db();
        let mut g = build_game(&db, [deck(8, 30), deck(1, 30)], 5);
        let me = player_mut(&mut g, Seat::First);
        me.hand.clear();
        me.board.push(unit(11, END_DRAW_THEN_IF, 1, 1));
        g.step(&db, Action::EndTurn).unwrap();
        assert_eq!(g.player(Seat::First).hand.len(), 1);
        assert_eq!(g.player(Seat::Second).life, 20);
    }

    /// 「その後、」は働くときに判定し直す。直前で引いたカードも数える（(card:10553312)） [rule:resolve.afterwards]。
    #[test]
    fn turn_end_conditions_after_sonogo_are_checked_when_they_run() {
        let db = faq_db();
        let mut g = build_game(&db, [deck(8, 30), deck(1, 30)], 5);
        let me = player_mut(&mut g, Seat::First);
        me.hand.clear();
        me.board.push(unit(11, END_DRAW_AFTERWARDS_IF, 1, 1));
        g.step(&db, Action::EndTurn).unwrap();
        assert_eq!(g.player(Seat::Second).life, 18);
    }

    /// ターン開始時のドローは、場のカードの「自分のターン開始時」より後の段にある。
    /// 空の手札を数える能力は0を読み、その後のドローで手札が1枚になる [rule:turn-start.order]。
    #[test]
    fn the_turn_start_draw_comes_after_the_turn_start_abilities() {
        let db = faq_db();
        let mut g = setup(&db, &[]);
        player_mut(&mut g, Seat::First)
            .board
            .push(unit(10, START_PING_BY_HAND, 1, 1));
        end_turns(&mut g, &db, 2);
        assert_eq!(g.player(Seat::First).hand.len(), 1, "the draw happened");
        assert_eq!(
            g.player(Seat::Second).life,
            20,
            "the ability read an empty hand before the draw"
        );
    }

    /// ターン終了時は、クレスト（付与された順）の後に場のカードが働く [rule:turn-end.crests-first]。
    /// クレストのドローを場のカードの能力が数える [rule:turn-end.order]。
    #[test]
    fn the_turn_end_runs_crests_before_the_board_cards() {
        let db = faq_db();
        let mut g = setup(&db, &[]);
        let me = player_mut(&mut g, Seat::First);
        me.leader_area.crests.push(crest_of(60, CREST_END_DRAW));
        me.board.push(unit(10, END_PING_BY_HAND, 1, 1));
        g.step(&db, Action::EndTurn).unwrap();
        assert_eq!(g.player(Seat::Second).life, 19);
    }

    /// 相手の「相手のターン終了時」の段にもクレストがあり、場のカードより先に働く [rule:turn-end.enemy-crests] [rule:turn-end.crests-first]。
    #[test]
    fn the_opponents_turn_end_runs_their_crests_before_their_board_cards() {
        let db = faq_db();
        let mut g = setup(&db, &[]);
        let op = player_mut(&mut g, Seat::Second);
        op.hand.clear();
        op.leader_area.crests.push(crest_of(60, CREST_OPP_END_DRAW));
        op.board.push(unit(10, OPP_END_PING_BY_HAND, 1, 1));
        g.step(&db, Action::EndTurn).unwrap();
        assert_eq!(g.player(Seat::First).life, 19);
    }

    /// クレストは付与された順に働く [rule:crest.turn-order] [rule:turn-end.crests-first]。先のクレストのダメージを、後のクレストの回復が打ち消す。
    #[test]
    fn turn_end_crests_work_in_grant_order() {
        let mut db = faq_db();
        for (id, effect) in [
            (470, Effect::Damage(Target::EnemyLeader, 1.into())),
            (471, Effect::Heal(Target::EnemyLeader, 1.into())),
        ] {
            db.insert(CardDef {
                id: CardId::new(id),
                name: "turn end crest".to_string(),
                kind: CardKind::Crest,
                abilities: vec![Ability::new(
                    Watch::on(Event::TurnEnd(TurnSide::Own)),
                    effect,
                )],
                ..Default::default()
            });
        }
        for (order, expected) in [([470, 471], 20), ([471, 470], 19)] {
            let mut g = setup(&db, &[]);
            {
                let me = player_mut(&mut g, Seat::First);
                for (i, &card) in order.iter().enumerate() {
                    me.leader_area.crests.push(crest_of(60 + i as u32, card));
                }
            }
            g.step(&db, Action::EndTurn).unwrap();
            assert_eq!(
                g.player(Seat::Second).life,
                expected,
                "crests in the order {order:?}"
            );
        }
    }

    /// ターン開始時も、クレストは付与された順に働く [rule:crest.turn-order]。
    #[test]
    fn turn_start_crests_work_in_grant_order() {
        let mut db = faq_db();
        for (id, effect) in [
            (472, Effect::Damage(Target::EnemyLeader, 1.into())),
            (473, Effect::Heal(Target::EnemyLeader, 1.into())),
        ] {
            db.insert(CardDef {
                id: CardId::new(id),
                name: "turn start crest".to_string(),
                kind: CardKind::Crest,
                abilities: vec![Ability::new(
                    Watch::on(Event::TurnStart(TurnSide::Own)),
                    effect,
                )],
                ..Default::default()
            });
        }
        for (order, expected) in [([472, 473], 20), ([473, 472], 19)] {
            let mut g = setup(&db, &[]);
            {
                let me = player_mut(&mut g, Seat::First);
                for (i, &card) in order.iter().enumerate() {
                    me.leader_area.crests.push(crest_of(60 + i as u32, card));
                }
            }
            end_turns(&mut g, &db, 2);
            assert_eq!(
                g.player(Seat::Second).life,
                expected,
                "crests in the order {order:?}"
            );
        }
    }
}

mod artifacts_and_puppets {
    use crate::cards::artifacts_and_puppets::*;

    use cardsim_core::{Action, Seat, ViewEvent};

    // 相手のターン終了時に自身を破壊するフォロワーが複数いると、場の左から順に破壊される [rule:turn-end.self-destroy-order]。
    #[test]
    fn puppets_are_destroyed_from_left_to_right_at_the_opponents_turn_end() {
        let db = portal_db();
        let mut g = setup(&db, &[]);
        player_mut(&mut g, Seat::First).board = vec![
            unit_with_tribes(600, PUPPET, 1, 1, cardsim_core::Tribes::PUPPETRY),
            unit_with_tribes(601, PUPPET, 1, 1, cardsim_core::Tribes::PUPPETRY),
        ];
        g.step(&db, Action::EndTurn).unwrap();
        let moments = g.step_recording(&db, Action::EndTurn).unwrap();
        let destroyed: Vec<_> = moments
            .iter()
            .filter_map(|moment| match moment.event {
                ViewEvent::Destroyed { unit, .. } => Some(unit),
                _ => None,
            })
            .collect();
        assert_eq!(
            destroyed,
            vec![crate::common::test_id(600), crate::common::test_id(601)],
            "destroyed from left to right"
        );
    }

    #[test]
    fn puppet_breaks_at_the_end_of_the_opponents_turn_only() {
        let db = portal_db();
        let mut g = setup(&db, &[]);
        player_mut(&mut g, Seat::First).board = vec![unit_with_tribes(
            600,
            PUPPET,
            1,
            1,
            cardsim_core::Tribes::PUPPETRY,
        )];
        g.step(&db, Action::EndTurn).unwrap();
        assert_eq!(g.player(Seat::First).board.len(), 1, "own turn end: stays");
        g.step(&db, Action::EndTurn).unwrap();
        assert!(
            g.player(Seat::First).board.is_empty(),
            "opponent's turn end: destroyed"
        );
    }
}

mod direct_summon {
    use crate::cards::ordering::*;

    use cardsim_core::{CardId, Effect, Seat};

    /// 【直接召喚】は場のカードの「自分のターン開始時」の後に解決する [rule:turn-start.order] [rule:turn-start.direct-summon]。
    ///
    /// `START_CHECKER` の「`DIRECT_SUMMONER` が場にあるなら」は、直接召喚より前の時点では成り立たないので3ダメージは入らない。
    /// `DIRECT_SUMMONER` は直接召喚で2/2で出た後、自身の【直接召喚】で出たときの能力で3/3になる。
    #[test]
    fn a_direct_summon_resolves_after_the_turn_start_abilities_of_the_board() {
        let db = order_db(Effect::Seq(vec![]));
        let mut g = setup(&db);
        let mut cards = vec![PLAIN; 30];
        cards[0] = DIRECT_SUMMONER;
        set_deck(&mut g, Seat::First, &cards);
        player_mut(&mut g, Seat::First).board = vec![unit(600, START_CHECKER)];

        // 2回ターンを終えると、先攻の次のターン開始になる。
        end_turns(&mut g, &db, 2);

        assert_eq!(
            g.player(Seat::Second).life,
            20,
            "the checker resolved before the summon"
        );
        let board = &g.player(Seat::First).board;
        let summoned = board
            .iter()
            .find(|u| u.card == CardId::new(DIRECT_SUMMONER))
            .expect("the direct summoner entered");
        assert_eq!(
            (summoned.atk, summoned.life),
            (3, 3),
            "its own direct summoned ability worked"
        );
    }

    /// 先攻のデッキに無いと両者に分かったカード。
    fn lacks(g: &cardsim_core::Game) -> Vec<CardId> {
        g.trace()
            .expect("a sealed game")
            .events()
            .filter_map(|event| match event {
                cardsim_core::Event::DeckLacks {
                    seat: Seat::First,
                    filter,
                    ..
                } => filter.certain().and_then(|filter| filter.card),
                _ => None,
            })
            .collect()
    }

    /// 場に空きがあるのに出なかったカードは、デッキに無いと両者に分かる [rule:zones.board-overflow-direct-summon]。
    /// 1枚出たときと、場が埋まっていたときは、残りがあるか分からない。
    #[test]
    fn a_direct_summon_that_did_not_happen_tells_that_the_deck_lacks_the_card() {
        let db = order_db(Effect::Seq(vec![]));
        for (in_deck, on_board, expected) in [
            (0, 0, vec![CardId::new(DIRECT_SUMMONER)]),
            (0, 4, vec![CardId::new(DIRECT_SUMMONER)]),
            (0, 5, vec![]),
            (1, 0, vec![]),
            (2, 0, vec![]),
            (1, 5, vec![]),
        ] {
            let mut g = setup(&db);
            let mut cards = vec![PLAIN; 30];
            cards[..in_deck].fill(DIRECT_SUMMONER);
            set_deck(&mut g, Seat::First, &cards);
            player_mut(&mut g, Seat::First).board =
                (0..on_board).map(|i| unit(600 + i, PLAIN)).collect();
            // 準備の間のターン開始で積んだ分は数えない。
            let before = lacks(&g).len();
            end_turns(&mut g, &db, 2);
            assert_eq!(
                lacks(&g)[before..],
                expected,
                "{in_deck} in the deck, {on_board} on the board"
            );
        }
    }
}

mod turn_start_order {
    use crate::cards::ordering::*;

    use cardsim_core::{Action, CardKind, Effect, Keywords, Seat, ViewEvent};

    /// ターン開始時の順 [rule:turn-start.order] [rule:turn-start.direct-summon]：
    /// 割れたアミュレットの破壊 → 場のカードの「自分のターン開始時」 → 【直接召喚】 → 割れたアミュレットの【ラストワード】 → 直接召喚で出たカードの誘発。
    #[test]
    fn the_turn_start_stages_report_their_events_in_order() {
        let db = order_db(Effect::Seq(vec![]));
        let mut g = setup(&db);
        let mut cards = vec![PLAIN; 30];
        cards[0] = DIRECT_SUMMONER;
        set_deck(&mut g, Seat::First, &cards);
        let mut amulet = make_unit(
            600,
            AMULET_LW_HEAL,
            CardKind::Amulet,
            0,
            0,
            Keywords::NONE,
            0,
        );
        amulet.countdown = Some(1);
        let me = player_mut(&mut g, Seat::First);
        me.life = 19;
        me.board = vec![amulet, unit(601, START_CHECKER)];

        // 1回目で先攻のターンが終わり、2回目で先攻の次のターン開始になる。
        g.step(&db, Action::EndTurn).unwrap();
        let moments = g.step_recording(&db, Action::EndTurn).unwrap();
        let steps: Vec<String> = moments
            .iter()
            .filter_map(|m| match m.event {
                ViewEvent::Destroyed { card, .. } => Some(format!("destroyed {}", card.raw())),
                ViewEvent::AbilityFired { card, .. } => Some(format!("fired {}", card.raw())),
                ViewEvent::Entered { card, .. } => Some(format!("entered {}", card.raw())),
                ViewEvent::LeaderHealed { seat, amount } => {
                    Some(format!("healed {seat:?} {amount}"))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            steps,
            vec![
                format!("destroyed {AMULET_LW_HEAL}"),
                format!("fired {START_CHECKER}"),
                format!("entered {DIRECT_SUMMONER}"),
                format!("fired {AMULET_LW_HEAL}"),
                "healed First 1".to_string(),
                format!("fired {DIRECT_SUMMONER}"),
            ]
        );
    }
}

mod turn_start_last_words {
    use crate::cards::ordering::*;

    use cardsim_core::{CardId, CardKind, Effect, Keywords, Seat};

    /// 割れたアミュレットの【ラストワード】は、同じターン開始時の場のカードの開始時をすべて積んだ後に処理待ちに入る [rule:turn-start.order]。
    ///
    /// 左にカウントダウン1のアミュレット、右に `START_CHECKER` を置く。
    /// アミュレットのラストワードが先に働けば `DIRECT_SUMMONER` が場に出て `START_CHECKER` が3ダメージを与える（相手の体力17）。
    /// 場のカードの開始時が先なら、その時点で `DIRECT_SUMMONER` は場に無く、ダメージは入らない（20）。
    #[test]
    fn an_amulet_last_word_works_after_the_turn_start_abilities_of_the_board() {
        let db = order_db(Effect::Seq(vec![]));
        let mut g = setup(&db);
        let mut amulet = make_unit(
            600,
            AMULET_LW_DIRECT,
            CardKind::Amulet,
            0,
            0,
            Keywords::NONE,
            0,
        );
        amulet.countdown = Some(1);
        player_mut(&mut g, Seat::First).board = vec![amulet, unit(601, START_CHECKER)];

        // 2回ターンを終えると、先攻の次のターン開始になる。
        end_turns(&mut g, &db, 2);

        assert_eq!(
            g.player(Seat::Second).life,
            20,
            "the checker resolved before the last word summoned the direct summoner"
        );
        assert!(
            g.player(Seat::First)
                .board
                .iter()
                .any(|u| u.card == CardId::new(DIRECT_SUMMONER)),
            "the last word summons the direct summoner after the checker"
        );
    }
}

mod turn_end_direct_summon {
    use crate::common::*;

    use cardsim_core::effect::Event;
    use cardsim_core::effect::Target;
    use cardsim_core::{
        Ability, Action, CardDb, CardDef, CardId, CardKind, Cond, Effect, Game, Keywords, Seat,
        TurnSide, Watch, Zone,
    };

    const TURN_END_SUMMONER: u32 = 480;
    const END_HURT_OWN_LEADER: u32 = 481;
    const END_HEAL_OWN_LEADER: u32 = 482;
    const END_DRAW_ONE: u32 = 483;
    const END_ADD_TO_DECK: u32 = 484;

    fn turn_end_db() -> CardDb {
        let mut db = db();
        let follower = |id: u32, name: &str, abilities: Vec<Ability>| CardDef {
            id: CardId::new(id),
            name: name.to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities,
            ..Default::default()
        };
        db.insert(follower(
            TURN_END_SUMMONER,
            "turn end direct summoner",
            vec![Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)).at(Zone::DECK),
                Effect::If(
                    Cond::OwnLeaderLifeAtMost(19),
                    Box::new(Effect::DirectSummon),
                ),
            )],
        ));
        db.insert(follower(
            END_HURT_OWN_LEADER,
            "turn end: 1 to own leader",
            vec![Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Effect::Damage(Target::OwnLeader, 1.into()),
            )],
        ));
        db.insert(follower(
            END_HEAL_OWN_LEADER,
            "turn end: heal own leader 1",
            vec![Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Effect::Heal(Target::OwnLeader, 1.into()),
            )],
        ));
        db.insert(follower(
            END_DRAW_ONE,
            "turn end: draw 1",
            vec![Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Effect::Draw(1.into()),
            )],
        ));
        db.insert(follower(
            END_ADD_TO_DECK,
            "turn end: add the summoner to own deck",
            vec![Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Effect::AddToDeck(CardId::new(TURN_END_SUMMONER), 1),
            )],
        ));
        db
    }

    fn game_with(db: &CardDb, life: i32, board_card: u32, deck_cards: &[u32]) -> Game {
        let mut g = build_game(db, [deck(1, 30), deck(1, 30)], 5);
        set_deck(&mut g, Seat::First, deck_cards);
        let me = player_mut(&mut g, Seat::First);
        me.life = life;
        me.hand.clear();
        me.board.push(make_unit(
            600,
            board_card,
            CardKind::Follower,
            1,
            1,
            Keywords::NONE,
            0,
        ));
        g
    }

    fn summoned(game: &Game) -> bool {
        game.player(Seat::First)
            .board
            .iter()
            .any(|u| u.card == CardId::new(TURN_END_SUMMONER))
    }

    /// ターン終了ボタンを押した時点で条件を満たさなければ、その後に条件を満たしても【直接召喚】しない [rule:turn-end.settled]。
    #[test]
    fn a_turn_end_direct_summon_is_not_decided_by_later_abilities() {
        let db = turn_end_db();
        let mut g = game_with(&db, 20, END_HURT_OWN_LEADER, &[TURN_END_SUMMONER]);
        g.step(&db, Action::EndTurn).unwrap();
        assert_eq!(g.player(Seat::First).life, 19);
        assert!(!summoned(&g));
    }

    /// ターン終了ボタンを押した時点で条件を満たせば、その後に条件を満たさなくなっても【直接召喚】する [rule:turn-end.settled]。
    #[test]
    fn a_turn_end_direct_summon_stays_decided_when_a_later_ability_changes_the_condition() {
        let db = turn_end_db();
        let mut g = game_with(&db, 19, END_HEAL_OWN_LEADER, &[TURN_END_SUMMONER]);
        g.step(&db, Action::EndTurn).unwrap();
        assert_eq!(g.player(Seat::First).life, 20);
        assert!(summoned(&g));
    }

    /// ターン終了ボタンを押した時点で条件を満たしていても、先に手札に引いたカードは【直接召喚】しない [rule:turn-end.settled]。
    #[test]
    fn a_turn_end_direct_summon_is_skipped_when_the_card_leaves_the_deck_first() {
        let db = turn_end_db();
        let mut g = game_with(&db, 19, END_DRAW_ONE, &[TURN_END_SUMMONER]);
        g.step(&db, Action::EndTurn).unwrap();
        assert!(
            g.player(Seat::First)
                .hand
                .iter()
                .any(|h| h.card() == CardId::new(TURN_END_SUMMONER))
        );
        assert!(!summoned(&g));
    }

    /// ターン終了ボタンを押した後にデッキへ入ったカードは出ないので、出なくてもデッキに無いとは言えない [rule:turn-end.settled]。
    #[test]
    fn a_missing_turn_end_direct_summon_says_nothing_once_a_card_entered_the_deck() {
        let db = turn_end_db();
        for (board_card, told) in [(END_HEAL_OWN_LEADER, true), (END_ADD_TO_DECK, false)] {
            let mut g = game_with(&db, 19, board_card, &[1; 5]);
            g.step(&db, Action::EndTurn).unwrap();
            assert!(!summoned(&g));
            let recorded = g
                .trace()
                .expect("a sealed game")
                .events()
                .any(|event| matches!(event, cardsim_core::Event::DeckLacks { .. }));
            assert_eq!(recorded, told, "{board_card}");
        }
    }
}

mod crest_last_words {
    use crate::cards::ordering::*;

    use cardsim_core::{CardId, Crest, Effect, Seat};

    /// クレストの【ラストワード】は、【直接召喚】の後に働く [rule:turn-start.order] [rule:turn-start.direct-summon]。
    ///
    /// 場を4枚にしておく。直接召喚の `DIRECT_SUMMONER` が先に出て場が5枚になり、クレストのラストワードの `ENTER_GROWER` はあふれて出られない。
    /// 場のカードで順を見る。
    #[test]
    fn a_crest_last_word_works_after_the_direct_summon() {
        let db = order_db(Effect::Seq(vec![]));
        let mut g = setup(&db);
        let mut cards = vec![PLAIN; 30];
        cards[0] = DIRECT_SUMMONER;
        set_deck(&mut g, Seat::First, &cards);
        let me = player_mut(&mut g, Seat::First);
        me.board = (600..604).map(|i| unit(i, PLAIN)).collect();
        me.leader_area.crests.push(Crest {
            id: test_id(700),
            card: CardId::new(CREST_LW),
            countdown: Some(1),
            once_used: false,
            options_used: 0,
            seq_step: 0,
        });

        // 2回ターンを終えると、先攻の次のターン開始になる。
        end_turns(&mut g, &db, 2);

        let board = &g.player(Seat::First).board;
        assert_eq!(board.len(), 5, "the board is full");
        assert!(
            board.iter().any(|u| u.card == CardId::new(DIRECT_SUMMONER)),
            "the direct summoner entered before the crest last word"
        );
        assert!(
            !board.iter().any(|u| u.card == CardId::new(ENTER_GROWER)),
            "the crest last word could not enter the full board"
        );
    }
}
