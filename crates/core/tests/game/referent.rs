//! 「それ」 [rule:referent.same-sentence]。

mod target_ranges {
    use crate::cards::target_ranges::*;

    use cardsim_core::{Action, CardId, Pick, Seat};

    // ----- 選んだカードと同名の相手のフォロワーすべて -------------------

    #[test]
    fn the_super_evolve_banishes_every_follower_with_the_chosen_name() {
        let db = target_ranges_db();
        let mut g = start(&db, &[1, 2, 3, 4]);
        my_unit(&mut g, 50, VEHARIYA, 1, 1);
        enemy_unit(&mut g, 60, 11, 4, 4); // 選ぶ
        enemy_unit(&mut g, 61, 11, 4, 4); // 同名
        enemy_unit(&mut g, 62, 2, 2, 2); // 別の名前
        let me = player_mut(&mut g, Seat::First);
        me.turns_taken = 7;
        me.sep = 2;
        g.turn = 7;
        g.step(&db, Action::SuperEvolve { unit: 0 })
            .expect("super evolve");
        // 【進化時】の選択は1回だけ（【超進化時】は【進化時】で選んだカードを指す）。
        assert_eq!(
            picks(&g, &db),
            vec![Pick::Enemy(0), Pick::Enemy(1), Pick::Enemy(2)]
        );
        g.step(&db, Action::Choose(Pick::Enemy(0))).expect("choose");
        let opp = g.player(Seat::Second);
        assert_eq!(opp.board.len(), 1, "the 2 of the same name are banished");
        assert_eq!(opp.board[0].card, CardId::new(2));
        assert!(
            g.pending.is_none(),
            "the super-evolve ability asks for no choice"
        );
    }
}

mod referents {
    use crate::cards::referents::*;
    use cardsim_core::effect::{ChoiceFilter, Target};
    use cardsim_core::{Ability, Action, CardId, Effect, Keywords, Seat, Trigger, Value};

    /// 読む前の2回の出す段は1つの文になる。「…と…を出す。それは…」は両方を取る。
    #[test]
    fn summons_before_a_read_stay_one_group() {
        let db = test_db(Ability::new(
            Trigger::Spell,
            Effect::Seq(vec![
                Effect::Summon(CardId::new(PAIR), 1.into()),
                Effect::Summon(CardId::new(PAIR), 1.into()),
                Effect::Buff(Target::Summoned, 1, 0),
            ]),
        ));
        let mut g = setup(&db);
        cast(&mut g, &db);
        let board = &g.player(Seat::First).board;
        assert_eq!(board.len(), 2);
        assert!(
            board.iter().all(|u| u.atk == 3),
            "both followers of the sentence are the referent: {board:?}"
        );
    }

    /// まとまりを読んでもまとまりは終わらない。「…を出し、そのカードに【疾走】を与えて+1/+0する」。
    #[test]
    fn a_group_survives_several_reads() {
        let db = test_db(Ability::new(
            Trigger::Spell,
            Effect::Seq(vec![
                Effect::Summon(CardId::new(PAIR), 1.into()),
                Effect::Grant(Target::Summoned, Keywords::STORM.into()),
                Effect::Buff(Target::Summoned, 1, 0),
            ]),
        ));
        let mut g = setup(&db);
        cast(&mut g, &db);
        let board = &g.player(Seat::First).board;
        assert_eq!(board.len(), 1);
        assert!(board[0].keywords.contains(Keywords::STORM));
        assert_eq!(board[0].atk, 3, "the second read still sees the group");
    }

    /// 読んだ後の出す段は新しいまとまりを始める。「…を出す。それは…。…を出す。それは…」。
    /// まとまりの区切りが無いと、2つ目のバフが1つ目にもかかる。
    #[test]
    fn a_summon_after_a_read_starts_a_new_group() {
        let db = test_db(Ability::new(
            Trigger::Spell,
            Effect::Seq(vec![
                Effect::Summon(CardId::new(PAIR), 1.into()),
                Effect::Buff(Target::Summoned, 2, 0),
                Effect::Summon(CardId::new(LONE), 1.into()),
                Effect::Buff(Target::Summoned, 1, 0),
            ]),
        ));
        let mut g = setup(&db);
        cast(&mut g, &db);
        let board = &g.player(Seat::First).board;
        assert_eq!(board.len(), 2);
        assert_eq!(board[0].card, CardId::new(PAIR));
        assert_eq!(board[0].atk, 4, "only the first sentence's +2/+0");
        assert_eq!(board[1].card, CardId::new(LONE));
        assert_eq!(board[1].atk, 2, "only the second sentence's +1/+0");
    }

    /// 【モード】の選択肢はそれぞれ自分の文になる。「それ」はほかの選択肢のカードを取らない。
    /// 両方が働くとき（【エンハンス】）でも [rule:referent.same-sentence]。
    #[test]
    fn modes_keep_their_own_groups() {
        let db = test_db(
            Ability::new(
                Trigger::Spell,
                Effect::Modes(vec![
                    Effect::Seq(vec![
                        Effect::Summon(CardId::new(PAIR), 1.into()),
                        Effect::Buff(Target::Summoned, 2, 0),
                    ]),
                    Effect::Seq(vec![
                        Effect::Summon(CardId::new(LONE), 1.into()),
                        Effect::Buff(Target::Summoned, 1, 0),
                    ]),
                ]),
            )
            // 数 == 選択肢の数：聞かずにすべての選択肢が働く。
            .choose(ChoiceFilter::Mode(2), 2),
        );
        let mut g = setup(&db);
        cast(&mut g, &db);
        let board = &g.player(Seat::First).board;
        assert_eq!(board.len(), 2);
        assert_eq!((board[0].card, board[0].atk), (CardId::new(PAIR), 4));
        assert_eq!((board[1].card, board[1].atk), (CardId::new(LONE), 2));
    }

    /// `Target::Added` も `Target::Summoned` と同じくまとまる。読んだ後に加えたカードには、次の段の「それ」は触れない。
    #[test]
    fn added_cards_after_a_read_form_a_new_group() {
        let db = test_db(Ability::new(
            Trigger::Spell,
            Effect::Seq(vec![
                Effect::AddToHand(CardId::new(CHEAP), 1.into()),
                Effect::ModifyCost(Target::Added, -1),
                Effect::AddToHand(CardId::new(PRICY), 1.into()),
                Effect::ModifyCost(Target::Added, -1),
            ]),
        ));
        let mut g = setup(&db);
        cast(&mut g, &db);
        let hand = &g.player(Seat::First).hand;
        assert_eq!(hand.len(), 2);
        assert_eq!(hand[0].card(), CardId::new(CHEAP));
        assert_eq!(hand[0].cost(db.get(hand[0].card())), 2, "3 - 1 once");
        assert_eq!(hand[1].card(), CardId::new(PRICY));
        assert_eq!(hand[1].cost(db.get(hand[1].card())), 3, "4 - 1 once");
    }

    /// 同じ発動の前の能力が加えたカードは `Target::AddedThisActivation` で指せる。
    /// 同じ能力が加えたカードは含まず（`Target::Added` の意味は変えない）、発動をまたがない。
    #[test]
    fn the_activation_added_group_is_only_the_earlier_abilities_of_its_activation() {
        let db = activation_db();

        // 前の【ファンファーレ】が加えたカードを、後の【ファンファーレ】が-1する。
        let mut g = activation_setup(&db, &[ENTRY, LATER]);
        g.step(&db, Action::Play { hand: 0 })
            .expect("the entry follower plays");
        assert_eq!(hand_cost(&g, &db, CHEAP), 2, "3 - 1");
        // 次の発動は前の発動のカードを指さない（`AddedThisActivation` は発動をまたがない）。
        g.step(&db, Action::Play { hand: 0 })
            .expect("the later follower plays");
        assert_eq!(
            hand_cost(&g, &db, CHEAP),
            2,
            "the group does not outlive its activation"
        );

        // 同じ能力の中で加えたカードは含まない（`Added` の意味は今のまま）。
        let mut g = activation_setup(&db, &[SAME]);
        g.step(&db, Action::Play { hand: 0 })
            .expect("the same-ability follower plays");
        assert_eq!(
            hand_cost(&g, &db, CHEAP),
            3,
            "cards added by the same ability are not in the group"
        );
    }

    /// `Value::AddedCost` は「それ」のまとまりではなく能力全体の合計になる。2回目に加える前に読んでもすでに加えた1枚目のコストは入る。
    #[test]
    fn added_cost_totals_the_whole_ability() {
        let db = test_db(Ability::new(
            Trigger::Spell,
            Effect::Seq(vec![
                Effect::AddToHand(CardId::new(CHEAP), 1.into()),
                Effect::Damage(Target::EnemyLeader, Value::AddedCost),
                Effect::AddToHand(CardId::new(PRICY), 1.into()),
                Effect::Damage(Target::EnemyLeader, Value::AddedCost),
            ]),
        ));
        let mut g = setup(&db);
        let before = g.player(Seat::Second).life;
        cast(&mut g, &db);
        assert_eq!(
            g.player(Seat::Second).life,
            before - 3 - 7,
            "3, then 3 + 4: the total keeps every card the ability added"
        );
    }

    /// 読んだ後に加えたカードは、記録でも新しいまとまりになる。
    /// まとまりを作り直さないと、2回目の `Target::Added` の変更が1回目の `Gathered` の当て先に付き、記録をたどり直した手札が実際と食い違う。
    #[test]
    fn a_new_add_after_a_read_gathers_a_new_group() {
        use cardsim_core::trace::{Event, Selector};

        let db = test_db(Ability::new(
            Trigger::Spell,
            Effect::Seq(vec![
                Effect::AddToHand(CardId::new(CHEAP), 1.into()),
                Effect::ModifyCost(Target::Added, -1),
                Effect::AddToHand(CardId::new(PRICY), 1.into()),
                Effect::ModifyCost(Target::Added, -1),
            ]),
        ));
        let mut g = setup(&db);
        cast(&mut g, &db);

        // 手札の操作は持ち主だけが知るので、`Private` の中の出来事も見る。
        let untwine = |event: &Event| match event {
            Event::Private { event, .. } => (**event).clone(),
            event => event.clone(),
        };
        let events: Vec<Event> = g
            .trace()
            .expect("the game records its trace")
            .events()
            .map(untwine)
            .collect();
        let gathered: Vec<(cardsim_core::trace::GroupRef, Vec<u32>)> = events
            .iter()
            .filter_map(|event| match event {
                Event::Gathered { group, cards, .. } => {
                    Some((*group, cards.truth.iter().map(|id| id.0).collect()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(gathered.len(), 2, "one group per add: {gathered:?}");
        assert_ne!(gathered[0].0, gathered[1].0, "the groups are different");
        let hand = &g.player(Seat::First).hand;
        assert_eq!(gathered[0].1, vec![hand[0].id.0], "the first add");
        assert_eq!(gathered[1].1, vec![hand[1].id.0], "the second add");

        // 2回目の変更の当て先は2回目のまとまりで、1回目のまとまりを指さない。
        let mutated: Vec<Selector> = events
            .iter()
            .filter_map(|event| match event {
                Event::Mutate { at, .. } => Some(at.clone()),
                _ => None,
            })
            .filter(|at| matches!(at, Selector::Group(_)))
            .collect();
        assert_eq!(
            mutated,
            vec![
                Selector::Group(gathered[0].0),
                Selector::Group(gathered[1].0)
            ],
            "each change points at the group of its own add"
        );
    }
}
