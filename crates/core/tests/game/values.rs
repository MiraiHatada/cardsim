//! 効果が数える値（`Value`）。

mod primitives {
    use crate::cards::primitives::*;
    use cardsim_core::effect::Target;
    use cardsim_core::{CardFilter, CardId, CardKind, Effect, Keywords, Phase, Seat, Value};

    /// 「…n枚を自分の場に出す」の枚数は `Value`。段が始まったときに1度だけ読み、0以下なら何もしない（`u8::MAX` を超える値は `u8::MAX`）。
    #[test]
    fn a_summon_count_is_read_once_when_the_step_starts() {
        // 0と負の数は何も出さない。
        for count in [0, -1] {
            let db = spell_db(
                Effect::Summon(CardId::new(LW_FOLLOWER), Value::Const(count)),
                None,
            );
            let mut g = setup(&db, 1);
            cast(&mut g, &db);
            assert!(g.player(Seat::First).board.is_empty(), "count {count}");
        }
        // 場のフォロワーを数える枚数は、1体目が出た後ではなく段の始まりで読む（1枚だけ出る）。
        let db = spell_db(
            Effect::Summon(CardId::new(LW_FOLLOWER), Value::AllyFollowerCount),
            None,
        );
        let mut g = setup(&db, 1);
        player_mut(&mut g, Seat::First).board = vec![make_unit(
            600,
            LW_FOLLOWER,
            CardKind::Follower,
            2,
            2,
            Keywords::NONE,
            0,
        )];
        cast(&mut g, &db);
        assert_eq!(
            g.player(Seat::First).board.len(),
            2,
            "the count is read before the first copy enters"
        );
    }

    /// 「…n枚を引く」「PPをn回復」「コピーn枚」の枚数も `Value`。
    /// 段が始まったときに1度だけ読み、0以下なら何もしない（枚数の読み方は `Summon` と同じ）。
    #[test]
    fn draw_and_pp_counts_are_read_once_when_the_step_starts() {
        // 0と負の数は引かない。
        for count in [0, -1] {
            let db = spell_db(Effect::Draw(Value::Const(count)), None);
            let mut g = setup(&db, 1);
            let deck_before = g.player(Seat::First).deck.len();
            cast(&mut g, &db);
            let me = g.player(Seat::First);
            assert_eq!(me.hand.len(), 0, "count {count}: no draw");
            assert_eq!(
                me.deck.len(),
                deck_before,
                "count {count}: the deck does not shrink"
            );
            assert!(
                matches!(g.phase, Phase::Main(_)),
                "count {count}: the game does not end"
            );
        }
        // 手札の枚数を数える枚数は、1枚引いた後ではなく段の始まりで読む（1枚だけ引く）。
        let db = spell_db(Effect::Draw(Value::HandCount(CardFilter::ANY)), None);
        let mut g = setup(&db, 1);
        player_mut(&mut g, Seat::First)
            .hand
            .push(make_hand_card(901, LW_FOLLOWER));
        // プレイした後の手札は1枚（LW_FOLLOWER）。段の始まりで読むので1枚だけ引く。
        cast(&mut g, &db);
        assert_eq!(g.player(Seat::First).hand.len(), 2, "draws just one");

        // 0と負の数の回復はPPを下げない。
        for count in [0, -1] {
            let db = spell_db(Effect::RecoverPp(Value::Const(count)), None);
            let mut g = setup(&db, 1);
            let me = player_mut(&mut g, Seat::First);
            me.max_pp = 10;
            me.pp = 3;
            cast(&mut g, &db);
            assert_eq!(
                g.player(Seat::First).pp,
                2,
                "count {count}: only the 1 of the play"
            );
        }
        // 他のフォロワーの枚数を数える回復は、段の始まりで1度だけ読む。
        let db = spell_db(Effect::RecoverPp(Value::OtherAllyFollowerCount), None);
        let mut g = setup(&db, 1);
        let me = player_mut(&mut g, Seat::First);
        me.max_pp = 10;
        me.pp = 3;
        me.board = vec![
            make_unit(
                600,
                LW_FOLLOWER,
                CardKind::Follower,
                2,
                2,
                Keywords::NONE,
                0,
            ),
            make_unit(
                601,
                LW_FOLLOWER,
                CardKind::Follower,
                2,
                2,
                Keywords::NONE,
                0,
            ),
        ];
        cast(&mut g, &db);
        assert_eq!(g.player(Seat::First).pp, 4, "3 - 1 + 2");

        // コピーの枚数：0と負の数は写さない。2なら2枚写る（段の始まりで1度だけ読む）。
        for (count, want) in [(0, 1), (-1, 1), (2, 3)] {
            let db = spell_db(
                Effect::CopyToBoard(Target::RandomAllyFollowers(1), Value::Const(count)),
                None,
            );
            let mut g = setup(&db, 1);
            player_mut(&mut g, Seat::First).board = vec![make_unit(
                600,
                LW_FOLLOWER,
                CardKind::Follower,
                2,
                2,
                Keywords::NONE,
                0,
            )];
            cast(&mut g, &db);
            assert_eq!(
                g.player(Seat::First).board.len(),
                want,
                "count {count}: the number of copies"
            );
        }
    }
}

mod counted_values {
    use crate::cards::counted_values::*;

    use cardsim_core::effect::Target;
    use cardsim_core::state::Faith;
    use cardsim_core::{
        Action, CardId, CardKind, Crest, Effect, Keywords, Pick, Seat, Trigger, Value,
    };

    // ----- 手札の枚数を値にする -----------------------------------------

    #[test]
    fn x_is_the_hand_size_after_the_draw_of_the_same_ability() {
        // 手札4枚（プレイするカードを含む）からプレイし、1枚引くので、解決時の手札は3 + 1 = 4枚。
        // 《カードQ&A:10111130》：手札9枚のときは9回復（プレイした1枚は抜け、引いた1枚は数える）。
        let db = counted_values_db();
        let mut g = start(&db, &[HAND_COUNT, 1, 2, 3]);
        player_mut(&mut g, Seat::First).life = 10;
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        let me = g.player(Seat::First);
        assert_eq!(me.hand.len(), 4, "3 + the 1 drawn");
        assert_eq!(me.life, 14, "10 + the 4 in hand");
    }

    // ----- 手札の〈タイプ〉・フォロワーの枚数を値にする -----------------

    #[test]
    fn x_counts_only_the_fairies_in_the_hand() {
        let mut db = counted_values_db();
        // 手札に入れておく1と2を妖精フォロワーにする（妖精フォロワーは2枚）。
        for id in [1u32, 2] {
            let mut def = db.get(CardId::new(id)).clone();
            def.tribes = FAIRY;
            db.insert(def);
        }
        let mut g = start(&db, &[HAND_FAIRIES, 1, 2, GOLEM]);
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        let me = g.player(Seat::First);
        assert_eq!(me.board.len(), 1);
        assert_eq!(
            (me.board[0].atk, me.board[0].life),
            (4, 4),
            "2/2 + 2 fairies"
        );
    }

    // ----- 自分の場の〈タイプ〉・フォロワーの枚数 -----------------------

    #[test]
    fn x_counts_the_golems_after_the_summon_of_the_same_ability() {
        let db = counted_values_db();
        let mut g = start(&db, &[1, 2, 3, 4]);
        my_unit(&mut g, 50, EMIL, 2, 2);
        my_unit_with_tribes(&mut g, 51, GOLEM, 1, 1, GOLEM_TRIBE);
        my_unit_with_tribes(&mut g, 52, GOLEM, 1, 1, GOLEM_TRIBE);
        let id = g.alloc_id();
        let enemy = make_unit_with_id(id, 11, CardKind::Follower, 5, 5, Keywords::NONE, 0);
        player_mut(&mut g, Seat::Second).board.push(enemy);
        // 【進化】は5ターン目から（先攻）。
        let me = player_mut(&mut g, Seat::First);
        me.turns_taken = 5;
        me.ep = 2;
        g.turn = 5;
        g.step(&db, Action::Evolve { unit: 0 }).expect("evolve");
        let me = g.player(Seat::First);
        assert_eq!(
            me.board
                .iter()
                .filter(|u| u.card == CardId::new(GOLEM))
                .count(),
            3,
            "one golem comes out"
        );
        assert_eq!(
            g.player(Seat::Second).board[0].life,
            2,
            "3 damage for 3 golems"
        );
    }

    // ----- 自分の場にある他のカードの数 ---------------------------------

    #[test]
    fn x_counts_the_other_cards_of_the_board_followers_and_amulets() {
        let db = counted_values_db();
        let mut g = start(&db, &[DESTROYER, 1, 2, 3]);
        my_unit(&mut g, 50, 1, 1, 1);
        my_unit(&mut g, 51, 2, 2, 2);
        let amulet = make_unit(52, 9, CardKind::Amulet, 0, 0, Keywords::NONE, 0);
        player_mut(&mut g, Seat::First).board.push(amulet);
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        let me = g.player(Seat::First);
        let played = me.board.last().expect("the played follower");
        assert_eq!(played.card, CardId::new(DESTROYER));
        // 他のカード3枚（フォロワー2・アミュレット1）。プレイしたフォロワー自身は数えない。
        assert_eq!((played.atk, played.life), (7, 7));
    }

    // ----- 自分のクレストの数 ------------------------------------------

    #[test]
    fn x_counts_the_crests_and_not_the_faiths() {
        let db = counted_values_db();
        let mut g = start(&db, &[CREST_COUNT, 1, 2, 3]);
        let me = player_mut(&mut g, Seat::First);
        for (i, card) in [CardId::new(600), CardId::new(601), CardId::new(602)]
            .iter()
            .enumerate()
        {
            me.leader_area.crests.push(Crest {
                id: test_id(900 + i as u32),
                card: *card,
                countdown: None,
                once_used: false,
                options_used: 0,
                seq_step: 0,
            });
        }
        // 信仰はクレストの数に入れない [rule:crest.count-excludes-faith]。
        me.leader_area.faiths.push(Faith {
            source: CardId::new(600),
            value: 3,
            granted: Vec::new(),
        });
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        assert_eq!(
            g.player(Seat::Second).life,
            17,
            "3 crests (faiths do not count)"
        );
    }

    // ----- この能力で破壊した枚数 --------------------------------------

    #[test]
    fn x_counts_what_this_ability_destroyed_before_the_damage_step() {
        let db = counted_values_db();
        let mut g = start(&db, &[SKULLFAIN, 1, 2, 3]);
        let a = make_unit(50, 9, CardKind::Amulet, 0, 0, Keywords::NONE, 0);
        let b = make_unit(51, 9, CardKind::Amulet, 0, 0, Keywords::NONE, 0);
        player_mut(&mut g, Seat::First).board.push(a);
        player_mut(&mut g, Seat::First).board.push(b);
        let id = g.alloc_id();
        let enemy = make_unit_with_id(id, 11, CardKind::Follower, 4, 5, Keywords::NONE, 0);
        player_mut(&mut g, Seat::Second).board.push(enemy);
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        assert_eq!(
            g.player(Seat::First).board.len(),
            1,
            "only the 2 own amulets are destroyed"
        );
        assert_eq!(g.player(Seat::Second).board[0].life, 3, "5 - 2");
        assert_eq!(g.player(Seat::Second).life, 18, "20 - 2");
    }

    // 破壊の段で実際に場から取り除いたカードだけを数える [rule:count.destroyed-by-ability]。
    // 前の段でダメージを受けて破壊されたカードや、破壊されずに残ったカードは数えない。
    #[test]
    fn x_counts_only_what_the_destroy_step_removed() {
        const DESTROY_THEN_COUNT: u32 = 51;
        let mut db = counted_values_db();
        db.insert(cardsim_core::CardDef {
            id: cardsim_core::CardId::new(DESTROY_THEN_COUNT),
            name: "destroy then count".to_string(),
            kind: cardsim_core::CardKind::Follower,
            cost: 1,
            atk: 4,
            life: 4,
            abilities: vec![cardsim_core::Ability::new(
                cardsim_core::Trigger::Fanfare,
                cardsim_core::Effect::Seq(vec![
                    cardsim_core::Effect::Damage(
                        cardsim_core::effect::Target::EnemyFollowers,
                        1.into(),
                    ),
                    cardsim_core::Effect::Destroy(cardsim_core::effect::Target::EnemyFollowers),
                    cardsim_core::Effect::Damage(
                        cardsim_core::effect::Target::EnemyLeader,
                        cardsim_core::Value::DestroyedCount,
                    ),
                ]),
            )],
            ..Default::default()
        });
        let mut g = start(&db, &[DESTROY_THEN_COUNT, 1, 2, 3]);
        let opp = player_mut(&mut g, Seat::Second);
        opp.board = vec![
            make_unit(60, 11, CardKind::Follower, 1, 1, Keywords::NONE, 0),
            make_unit(61, 11, CardKind::Follower, 1, 3, Keywords::NONE, 0),
            make_unit(62, 11, CardKind::Follower, 1, 3, Keywords::NONE, 0),
        ];
        opp.board[2].keyword_parts = cardsim_core::Timed::settled(Keywords::INDESTRUCTIBLE);
        opp.board[2].refresh_keywords();
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        let opp = g.player(Seat::Second);
        assert_eq!(
            opp.board.len(),
            1,
            "the damage death and the indestructible follower stay out of the count"
        );
        assert_eq!(opp.board[0].id, test_id(62));
        assert_eq!(opp.board[0].life, 2, "1 damage");
        assert_eq!(opp.life, 19, "only the one destroyed follower counts");
    }

    /// 相手の場と自分の場の枚数の差は、その段を解決する時点で数え直す [rule:cond.board-difference-at-resolve]。
    #[test]
    fn the_board_difference_is_read_when_the_destroy_step_runs() {
        const DIFFERENCE_AFTER_OWN_DESTROY: u32 = 52;
        let mut db = counted_values_db();
        db.insert(cardsim_core::CardDef {
            id: CardId::new(DIFFERENCE_AFTER_OWN_DESTROY),
            name: "difference after own destroy".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![cardsim_core::Ability::new(
                Trigger::Spell,
                Effect::Seq(vec![
                    Effect::Destroy(Target::AllyFollowers),
                    Effect::DestroyRandomEnemyFollowers(Value::EnemyMinusAllyFollowerCount),
                ]),
            )],
            ..Default::default()
        });
        let mut g = start(&db, &[DIFFERENCE_AFTER_OWN_DESTROY, 1, 2, 3]);
        player_mut(&mut g, Seat::First).board = vec![
            make_unit(50, 1, CardKind::Follower, 1, 1, Keywords::NONE, 0),
            make_unit(51, 1, CardKind::Follower, 1, 1, Keywords::NONE, 0),
        ];
        player_mut(&mut g, Seat::Second).board = vec![
            make_unit(60, 11, CardKind::Follower, 4, 4, Keywords::NONE, 0),
            make_unit(61, 11, CardKind::Follower, 4, 4, Keywords::NONE, 0),
            make_unit(62, 11, CardKind::Follower, 4, 4, Keywords::NONE, 0),
            make_unit(63, 11, CardKind::Follower, 4, 4, Keywords::NONE, 0),
        ];
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        assert_eq!(
            g.player(Seat::Second).board.len(),
            0,
            "X is 4 - 0 after the own followers are destroyed"
        );
    }

    // ----- 選んだカードの体力 ------------------------------------------

    #[test]
    fn x_is_the_life_of_the_chosen_follower_after_its_buff() {
        let db = counted_values_db();
        let mut g = start(&db, &[DIVINE_GUARD, 1, 2, 3]);
        my_unit(&mut g, 50, 3, 3, 3); // 守護3/3
        let id = g.alloc_id();
        let enemy = make_unit_with_id(id, 11, CardKind::Follower, 2, 6, Keywords::NONE, 0);
        player_mut(&mut g, Seat::Second).board.push(enemy);
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        g.step(&db, Action::Choose(Pick::Ally(0)))
            .expect("choose the own follower");
        assert_eq!(
            g.player(Seat::First).board[0].life,
            4,
            "the life is read after the +0/+1"
        );
        assert_eq!(g.player(Seat::Second).board[0].life, 2, "6 - 4");
    }

    // ----- このターンに破壊された〈タイプ〉の印刷されたステータスの合計 ---

    #[test]
    fn x_and_y_sum_the_printed_stats_of_the_shikigami_destroyed_this_turn() {
        let db = counted_values_db();
        let mut g = start(&db, &[DESTROY_SHIKIGAMI, 1, 2, 3]);
        my_unit_with_tribes(&mut g, 50, SHIKIGAMI_A, 4, 5, SHIKIGAMI);
        my_unit_with_tribes(&mut g, 51, SHIKIGAMI_B, 3, 3, SHIKIGAMI);
        my_unit(&mut g, 52, 1, 1, 1); // 式神でないフォロワーは数えない
        g.step(&db, Action::Play { hand: 0 }).expect("play them");
        let me = player_mut(&mut g, Seat::First);
        assert_eq!(
            me.tally.destroyed_followers_this_turn,
            vec![CardId::new(SHIKIGAMI_A), CardId::new(SHIKIGAMI_B)]
        );
        me.hand = vec![make_hand_card(200, NOBLE)];
        me.pp = 10;
        g.step(&db, Action::Play { hand: 0 })
            .expect("play the noble");
        let played = g.player(Seat::First).board.last().expect("noble");
        // 1/1 + (4 + 3)/(5 + 3) = 8/9。破壊されたカードの印刷された値で数える 《FAQ:s99nerwk4》。
        assert_eq!((played.atk, played.life), (8, 9));
    }

    #[test]
    fn the_record_of_this_turns_destroyed_followers_goes_away_with_the_turn() {
        let db = counted_values_db();
        let mut g = start(&db, &[DESTROY_SHIKIGAMI, 1, 2, 3]);
        my_unit_with_tribes(&mut g, 50, SHIKIGAMI_A, 4, 5, SHIKIGAMI);
        g.step(&db, Action::Play { hand: 0 }).expect("destroy it");
        end_turns(&mut g, &db, 2);
        assert!(
            g.player(Seat::First)
                .tally
                .destroyed_followers_this_turn
                .is_empty(),
            "gone when the turn changes"
        );
        player_mut(&mut g, Seat::First).hand = vec![make_hand_card(200, NOBLE)];
        player_mut(&mut g, Seat::First).pp = 10;
        g.step(&db, Action::Play { hand: 0 })
            .expect("play the noble");
        let played = g.player(Seat::First).board.last().expect("noble");
        assert_eq!((played.atk, played.life), (1, 1), "no record, so +0/+0");
    }
}

mod effect_steps {
    use crate::cards::effect_steps::*;

    use cardsim_core::{Action, CardId, Seat};

    // ----- `Value::HandCount` の絞りは `CardFilter` ---------------------

    #[test]
    fn the_hand_count_takes_the_kind_and_the_tribe_from_the_filter() {
        let db = effect_steps_db();
        // 手札：プレイするカード・人形2枚・人形でないフォロワー・スペル → 人形フォロワーは2枚。
        let mut g = start(&db, &[HAND_PUPPETS, PUPPET, PUPPET, 2, 8]);
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        let me = g.player(Seat::First);
        let played = me.board.last().expect("the played follower");
        assert_eq!(played.atk, 4, "2 + 2 puppet followers");
    }

    #[test]
    fn the_hand_count_takes_the_class_from_the_filter() {
        let mut db = effect_steps_db();
        let mut rune = db.get(CardId::new(2)).clone();
        rune.class = cardsim_core::Class::Rune;
        db.insert(rune);
        // 手札：プレイするカード・ウィッチ2枚・ニュートラル1枚 → 2。
        let mut g = start(&db, &[HAND_RUNE, 2, 2, 3]);
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        let me = g.player(Seat::First);
        let played = me.board.last().expect("the played follower");
        assert_eq!(played.atk, 4, "2 + 2 rune cards");
    }
}

/// これのカウントを読む値。
mod this_countdown {
    use crate::cards::builders::*;
    use cardsim_core::effect::{Event, Target};
    use cardsim_core::{Ability, Action, Effect, Seat, TurnSide, Value, Watch};

    const TICK: u32 = 580;

    #[test]
    fn a_crest_reads_its_own_countdown() {
        let db = db_with([crest(
            TICK,
            Some(3),
            vec![Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Effect::Damage(Target::EnemyLeader, Value::ThisCountdown),
            )],
        )]);
        let mut g = setup(&db, &[]);
        let mut held = crest_of(1, TICK);
        held.countdown = Some(3);
        player_mut(&mut g, Seat::First)
            .leader_area
            .crests
            .push(held);
        g.step(&db, Action::EndTurn).unwrap();
        assert_eq!(g.player(Seat::Second).life, 17);
        g.step(&db, Action::EndTurn).unwrap();
        g.step(&db, Action::EndTurn).unwrap();
        assert_eq!(g.player(Seat::Second).life, 15, "the countdown is now 2");
    }
}

/// 条件のフィルターのコストが選んだカードを読むなら、その条件で分かれる値も解決前には決まらない。
#[test]
fn a_condition_whose_filter_reads_a_choice_is_decided_during_the_resolution() {
    use cardsim_core::effect::CardFilter;
    use cardsim_core::{Cond, Value};

    let value = |cost: Value| {
        let filter = CardFilter {
            cost: Some(Box::new(cost)),
            ..CardFilter::ANY
        };
        Value::when(Cond::HandAndDeckAtLeast(filter, 1), 2, 1)
    };
    assert!(value(Value::ChosenAttack(0)).reads_resolution());
    assert!(!value(Value::Combo).reads_resolution());
}
