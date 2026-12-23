//! ランダム [rule:random.distinct] ほか。

use cardsim_core::{Game, RandomClass};

/// 記録に積まれた乱数の区分。
fn random_classes(game: &Game) -> Vec<RandomClass> {
    game.trace()
        .expect("the game is sealed")
        .events()
        .filter_map(|event| match event {
            cardsim_core::Event::Random { class, .. } => Some(*class),
            _ => None,
        })
        .collect()
}

mod primitives {
    use crate::cards::primitives::*;
    use cardsim_core::effect::Target;
    use cardsim_core::{Effect, Keywords, Seat};

    #[test]
    fn random_damage_hits_distinct_followers_including_aura() {
        let db = spell_db(
            Effect::Damage(Target::RandomEnemyFollowers(2), 1.into()),
            None,
        );
        let mut hits_on_aura = 0;
        for seed in 0..40 {
            let mut g = setup(&db, seed);
            enemy(
                &mut g,
                &[
                    (500, 2, 5, Keywords::NONE),
                    (501, 2, 5, Keywords::AURA),
                    (502, 2, 5, Keywords::AMBUSH),
                ],
            );
            let start = super::random_classes(&g).len();
            cast(&mut g, &db);
            assert!(
                super::random_classes(&g)[start..]
                    .iter()
                    .all(|&class| class == cardsim_core::RandomClass::Public),
                "the random damage is public"
            );
            let board = &g.player(Seat::Second).board;
            let damaged: Vec<_> = board.iter().filter(|u| u.life == 4).collect();
            assert_eq!(damaged.len(), 2, "two distinct targets (seed {seed})");
            assert!(board.iter().all(|u| u.life >= 4));
            hits_on_aura += usize::from(board[1].life == 4);
        }
        assert!(
            hits_on_aura > 0,
            "aura does not protect from random effects"
        );
    }

    #[test]
    fn random_damage_with_fewer_targets_hits_what_exists() {
        let db = spell_db(
            Effect::Damage(Target::RandomEnemyFollowers(3), 2.into()),
            None,
        );
        let mut g = setup(&db, 1);
        enemy(&mut g, &[(500, 2, 5, Keywords::NONE)]);
        cast(&mut g, &db);
        assert_eq!(g.player(Seat::Second).board[0].life, 3);
    }

    #[test]
    fn repeat_rerolls_random_targets_after_deaths() {
        // 体力3のフォロワー2体に「3ダメージをランダムな1枚へ」を2回：1体目は2回目の対象を選ぶ前に死ぬので、いつも両方が死ぬ [rule:random.repeat-redraw]。
        let db = spell_db(
            Effect::Repeat(
                2,
                Box::new(Effect::Damage(Target::RandomEnemyFollowers(1), 3.into())),
            ),
            None,
        );
        for seed in 0..20 {
            let mut g = setup(&db, seed);
            enemy(
                &mut g,
                &[(500, 2, 3, Keywords::NONE), (501, 2, 3, Keywords::NONE)],
            );
            cast(&mut g, &db);
            assert!(g.player(Seat::Second).board.is_empty(), "seed {seed}");
        }
    }
}

mod target_ranges {
    use crate::cards::target_ranges::*;
    use cardsim_core::action::Target as ActionTarget;

    use cardsim_core::{Action, Seat};

    // ----- 交戦していないフォロワーをランダムに1枚 ---------------------

    // 交戦相手でないフォロワーからランダムに1枚選ぶ [rule:random.not-engaged]。
    #[test]
    fn the_random_pick_leaves_out_the_engaged_follower() {
        let db = target_ranges_db();
        let mut g = start(&db, &[1, 2, 3, 4]);
        my_unit(&mut g, 50, AGNES, 3, 4);
        my_amulet(&mut g, 51);
        my_amulet(&mut g, 52);
        enemy_unit(&mut g, 60, 2, 1, 1); // 交戦相手
        enemy_unit(&mut g, 61, 2, 1, 1); // 交戦相手でない（61が選ばれる）
        // 【攻撃時】は交戦の前に働く。交戦相手は候補に無いので、残りの1枚が破壊される。
        g.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: ActionTarget::Follower(0),
            },
        )
        .expect("attack");
        let opp = g.player(Seat::Second);
        assert_eq!(
            opp.board.len(),
            0,
            "one destroyed by the ability, one by the clash"
        );
        let me = g.player(Seat::First);
        assert_eq!(me.board[0].life, 3, "the 3/4 took 1 damage");
    }

    #[test]
    fn the_random_pick_needs_two_amulet() {
        let db = target_ranges_db();
        let mut g = start(&db, &[1, 2, 3, 4]);
        my_unit(&mut g, 50, AGNES, 3, 4);
        my_amulet(&mut g, 51); // アミュレットは1枚だけ
        enemy_unit(&mut g, 60, 2, 1, 1);
        enemy_unit(&mut g, 61, 2, 2, 2);
        g.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: ActionTarget::Follower(0),
            },
        )
        .expect("attack");
        let opp = g.player(Seat::Second);
        assert_eq!(
            opp.board.len(),
            1,
            "the ability does nothing (only the engaged follower dies)"
        );
        assert_eq!(opp.board[0].id, test_id(61));
    }
}

mod values {
    use crate::cards::primitives::*;

    use cardsim_core::effect::{FaithDef, FaithGain, RandomDamagePool};
    use cardsim_core::{
        Ability, Action, CardDb, CardDef, CardFilter, CardId, CardKind, Effect, Game, OptionReveal,
        RandomValue, ReserveState, Seat, Trigger,
    };

    /// 記録に積まれた乱数の値。
    fn random_values(game: &Game) -> Vec<RandomValue> {
        game.trace()
            .expect("the game is sealed")
            .events()
            .filter_map(|event| match event {
                cardsim_core::Event::Random { value, .. } => Some(value.truth.clone()),
                _ => None,
            })
            .collect()
    }

    /// 乱数の列は区分によらず1本で、区分と席は選ぶ値を変えない。
    /// 区分を混ぜて続けて引いた値の並びが、同じ盤面から区分を固定して同じ回数引いた値の並びと等しいことを確かめる。
    #[test]
    fn the_seat_and_the_class_do_not_change_the_random_stream() {
        let db = spell_db(Effect::Draw(1.into()), None);
        let game = castable(&db, &[1, 2, 3], 7);
        let start = super::random_classes(&game).len();
        let candidates: Vec<RandomValue> = [1, 2, 3, 4]
            .iter()
            .map(|&card| RandomValue::Card(CardId::new(card)))
            .collect();
        const DRAWS: usize = 5;
        // 区分と席を混ぜて引く。
        let mut mixed = game.clone();
        let mixed_values: Vec<RandomValue> = (0..DRAWS)
            .map(|index| match index % 4 {
                0 => mixed.random_public(&candidates),
                1 => mixed.random_constrained(Seat::First, &candidates),
                2 => mixed.random_constrained(Seat::Second, &candidates),
                _ => mixed.random_private(Seat::Second, &candidates),
            })
            .collect();
        // 同じ盤面から、区分を固定して同じ回数引く。
        let mut public = game.clone();
        let public_values: Vec<RandomValue> = (0..DRAWS)
            .map(|_| public.random_public(&candidates))
            .collect();
        let mut constrained = game.clone();
        let constrained_values: Vec<RandomValue> = (0..DRAWS)
            .map(|_| constrained.random_constrained(Seat::Second, &candidates))
            .collect();
        let mut private = game.clone();
        let private_values: Vec<RandomValue> = (0..DRAWS)
            .map(|_| private.random_private(Seat::Second, &candidates))
            .collect();
        assert_eq!(
            mixed_values, public_values,
            "the class does not change the stream"
        );
        assert_eq!(
            mixed_values, constrained_values,
            "the class does not change the stream"
        );
        assert_eq!(
            mixed_values, private_values,
            "the class does not change the stream"
        );
        let expected_classes: Vec<cardsim_core::RandomClass> = (0..DRAWS)
            .map(|index| match index % 4 {
                0 => cardsim_core::RandomClass::Public,
                1 | 2 => cardsim_core::RandomClass::Constrained,
                _ => cardsim_core::RandomClass::Private,
            })
            .collect();
        assert_eq!(
            &super::random_classes(&mixed)[start..],
            &expected_classes[..]
        );
    }

    /// 既定から `change` だけを変えた状態の値。
    fn state(change: impl FnOnce(&mut cardsim_core::ReserveState)) -> Option<Box<ReserveState>> {
        let mut state = ReserveState::default();
        change(&mut state);
        Some(Box::new(state))
    }

    #[test]
    fn a_summon_from_the_deck_is_not_a_draw() {
        let db = spell_db(
            Effect::SummonFromDeck {
                filter: CardFilter::ANY,
                count: 1,
                distinct: false,
            },
            None,
        );
        let mut game = castable(&db, &[1, 2, 3], 21);
        let start = game.trace().expect("the game is sealed").len();
        game.step(&db, Action::Play { hand: 0 })
            .expect("the summon resolves");
        let draws: Vec<bool> = game
            .trace()
            .expect("the game is sealed")
            .events()
            .skip(start)
            .filter_map(|event| match event {
                cardsim_core::Event::Random { drew, .. } => Some(*drew),
                _ => None,
            })
            .collect();
        assert_eq!(draws, vec![false], "a summon from the deck is not a draw");
        let classes: Vec<cardsim_core::RandomClass> = game
            .trace()
            .expect("the game is sealed")
            .events()
            .skip(start)
            .filter_map(|event| match event {
                cardsim_core::Event::Random { class, .. } => Some(*class),
                _ => None,
            })
            .collect();
        assert_eq!(
            classes,
            vec![cardsim_core::RandomClass::Constrained],
            "a summon from the deck is constrained"
        );
    }

    /// `action` を働かせたときに積まれた値を、その前の盤面に与え直して同じ盤面になることを確かめる。
    fn replay_with_values(
        before: &Game,
        db: &CardDb,
        action: Action,
        seed: u64,
    ) -> (Vec<RandomValue>, Game) {
        let start = random_values(before).len();
        let mut actual = before.clone();
        actual.step(db, action).expect("the action succeeds");
        let values: Vec<RandomValue> = random_values(&actual)[start..].to_vec();
        let mut replay = before.clone();
        replay.give_values(values.clone());
        replay
            .step(db, action)
            .expect("the given values replay the action");
        assert_eq!(
            replay.state_hash(),
            actual.state_hash(),
            "seed {seed}: the values replay the board"
        );
        assert_eq!(random_values(&replay), random_values(&actual));
        (values, actual)
    }

    /// 先攻がスペル1枚を持ち、山札を差し替えた盤面。
    fn castable(db: &CardDb, cards: &[u32], seed: u64) -> Game {
        castable_spell(db, SPELL, cards, seed)
    }

    /// `castable` の手札のスペルを `spell` に替えた盤面。
    fn castable_spell(db: &CardDb, spell: u32, cards: &[u32], seed: u64) -> Game {
        let mut game = build_game(db, [deck(1, 30), deck(1, 30)], seed);
        set_deck(&mut game, Seat::First, cards);
        let me = player_mut(&mut game, Seat::First);
        me.hand = vec![make_hand_card(900, spell)];
        me.max_pp = 5;
        me.pp = 5;
        game
    }

    #[test]
    fn a_draw_emits_the_card_it_took_and_its_state() {
        let db = spell_db(Effect::Draw(2.into()), None);
        let mut game = castable(&db, &[1, 2, 3, 4], 1);
        // 同じカードIDで状態の違う2枚と、別のカード1枚を山札に置く。
        let plain = deck_card(&mut game, 1);
        let mut changed = deck_card(&mut game, 1);
        changed.state_mut().cost = cardsim_core::Timed::settled(3);
        let other = deck_card(&mut game, 2);
        let plain_id = plain.id;
        player_mut(&mut game, Seat::First).deck = vec![plain, changed, other].into();
        // 最初の引きがどちらになるかに頼らないよう、値を与えて引く順を固定する。
        let first = RandomValue::DeckCard {
            seat: Seat::First,
            card: CardId::new(1),
            state: None,
        };
        let second = RandomValue::DeckCard {
            seat: Seat::First,
            card: CardId::new(2),
            state: None,
        };
        game.give_values(vec![first.clone(), second.clone()]);
        let class_start = super::random_classes(&game).len();
        let start = random_values(&game).len();
        game.step(&db, Action::Play { hand: 0 })
            .expect("the given values draw the cards");
        assert_eq!(
            &super::random_classes(&game)[class_start..],
            &[cardsim_core::RandomClass::Constrained; 2],
            "a draw is constrained"
        );
        let values = &random_values(&game)[start..];
        assert_eq!(values.len(), 2, "one value per drawn card");
        assert_eq!(values, [first, second]);
        // 印刷されたままの状態の1枚が引かれている。
        let hand = &game.player(Seat::First).hand;
        assert!(
            hand.iter()
                .any(|card| card.id == plain_id && card.state().cost.permanent() == 0),
            "the value with no state draws the plain card"
        );
        assert!(
            hand.iter().any(|card| card.card() == CardId::new(2)),
            "the other card is drawn too"
        );
    }

    /// ドローの記録は、区分・席・候補の数・値・引いた印を1つの出来事に持つ。
    #[test]
    fn a_draw_records_the_class_the_seat_the_count_the_value_and_the_draw_mark() {
        let db = spell_db(Effect::Draw(1.into()), None);
        let mut game = castable(&db, &[1, 2, 3], 1);
        let start = game.trace().expect("the game is sealed").len();
        game.step(&db, Action::Play { hand: 0 })
            .expect("the draw resolves");
        let picked = game
            .trace()
            .expect("the game is sealed")
            .events()
            .skip(start)
            .find_map(|event| match event {
                cardsim_core::Event::Random {
                    class,
                    seat,
                    n,
                    value,
                    drew,
                } => Some((
                    *class,
                    *seat,
                    n.truth,
                    n.known_to,
                    value.truth.clone(),
                    *drew,
                )),
                _ => None,
            })
            .expect("the draw emits a value");
        assert_eq!(picked.0, cardsim_core::RandomClass::Constrained);
        assert_eq!(picked.1, Seat::First);
        assert_eq!(picked.2, 3, "the count is the candidates of the draw");
        assert_eq!(
            picked.3,
            cardsim_core::SeatSet::NONE,
            "the deck owner does not know which card the random took"
        );
        assert!(
            matches!(
                &picked.4,
                RandomValue::DeckCard {
                    seat: Seat::First,
                    ..
                }
            ),
            "the value is the deck card: {:?}",
            picked.4
        );
        assert!(picked.5, "a draw is marked as a draw");
    }

    #[test]
    fn a_returned_card_with_a_state_emits_its_state() {
        // 山札のカードの状態を直接変えず、手札から状態を保ったまま戻した1枚を、状態の値で引く。
        let mut db = spell_db(Effect::Draw(1.into()), None);
        db.insert(CardDef {
            id: CardId::new(241),
            name: "return to deck".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![
                Ability::new(Trigger::Spell, Effect::HandToDeck(0))
                    .choose(cardsim_core::ChoiceFilter::AllyHandCard, 1),
            ],
            ..Default::default()
        });
        let mut game = build_game(&db, [deck(1, 30), deck(1, 30)], 5);
        set_deck(&mut game, Seat::First, &[1]);
        let mut buffed = make_hand_card(902, 1);
        buffed.state_mut().cost = cardsim_core::Timed::settled(1);
        let me = player_mut(&mut game, Seat::First);
        me.hand = vec![make_hand_card(900, 241), make_hand_card(901, SPELL), buffed];
        me.max_pp = 5;
        me.pp = 5;

        // 手札のカードを、状態を保ったまま山札に戻す [rule:hand-to-deck.keeps]。
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        game.step(&db, Action::Choose(cardsim_core::Pick::Hand(1)))
            .unwrap();
        assert_eq!(game.player(Seat::First).deck.len(), 2);

        // 戻した1枚の状態の値で引く。スペルをプレイしたので、手札にあったカードはスペルブーストを1回受けた状態で戻る。
        let returned = state(|state| {
            state.cost = cardsim_core::Timed::settled(1);
            state.spellboosts = 1;
        });
        let start = random_values(&game).len();
        game.give_values(vec![RandomValue::DeckCard {
            seat: Seat::First,
            card: CardId::new(1),
            state: returned,
        }]);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let values = &random_values(&game)[start..];
        assert_eq!(values.len(), 1);
        assert!(
            matches!(
                &values[0],
                RandomValue::DeckCard { state: Some(state), .. }
                    if state.cost.permanent() == 1 && state.spellboosts == 1
            ),
            "{values:?}"
        );
        let hand = &game.player(Seat::First).hand;
        assert_eq!(hand.len(), 1);
        assert_eq!(hand[0].card(), CardId::new(1));
        assert_eq!(
            (
                hand[0].state().cost.permanent(),
                hand[0].state().spellboosts
            ),
            (1, 1),
            "the returned card keeps its state"
        );
    }

    #[test]
    fn a_card_state_can_be_given_to_pick_the_card() {
        let db = spell_db(Effect::Draw(1.into()), None);
        let mut game = castable(&db, &[1, 1], 2);
        let plain = deck_card(&mut game, 1);
        let mut changed = deck_card(&mut game, 1);
        changed.state_mut().cost = cardsim_core::Timed::settled(3);
        let (plain_id, changed_id) = (plain.id, changed.id);
        player_mut(&mut game, Seat::First).deck = vec![plain, changed].into();
        let mut first = game.clone();
        first.give_values(vec![RandomValue::DeckCard {
            seat: Seat::First,
            card: CardId::new(1),
            state: None,
        }]);
        first.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(first.player(Seat::First).hand[0].id, plain_id);
        let mut second = game.clone();
        second.give_values(vec![RandomValue::DeckCard {
            seat: Seat::First,
            card: CardId::new(1),
            state: state(|state| state.cost = cardsim_core::Timed::settled(3)),
        }]);
        second.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(second.player(Seat::First).hand[0].id, changed_id);
    }

    #[test]
    fn the_same_state_has_no_state() {
        let db = spell_db(Effect::Draw(1.into()), None);
        let mut game = castable(&db, &[1, 1], 3);
        let one = deck_card(&mut game, 1);
        let two = deck_card(&mut game, 1);
        player_mut(&mut game, Seat::First).deck = vec![one, two].into();
        let mut replay = game.clone();
        replay.give_values(vec![RandomValue::DeckCard {
            seat: Seat::First,
            card: CardId::new(1),
            state: None,
        }]);
        replay.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(replay.player(Seat::First).hand.len(), 1);
        assert!(
            random_values(&replay)
                .last()
                .is_some_and(|value| matches!(value, RandomValue::DeckCard { state: None, .. }))
        );
    }

    #[test]
    fn a_value_that_is_not_a_candidate_fails_and_keeps_the_board() {
        let db = spell_db(Effect::Draw(1.into()), None);
        let game = castable(&db, &[1, 2, 3], 4);
        let before = game.state_hash();
        for value in [
            // 山札に無いカード。
            RandomValue::DeckCard {
                seat: Seat::First,
                card: CardId::new(4),
                state: None,
            },
            // 山札にあるが、状態の合う候補が無いカード。
            RandomValue::DeckCard {
                seat: Seat::First,
                card: CardId::new(1),
                state: state(|state| state.cost = cardsim_core::Timed::settled(9)),
            },
            // 種類の違う値。
            RandomValue::HandCard {
                seat: Seat::First,
                position: 1,
                card: CardId::new(1),
            },
            // 席の違う値。
            RandomValue::DeckCard {
                seat: Seat::Second,
                card: CardId::new(1),
                state: None,
            },
        ] {
            let mut game = game.clone();
            game.give_values(vec![value]);
            assert_eq!(
                game.step(&db, Action::Play { hand: 0 }),
                Err(cardsim_core::ActionError::RandomValue)
            );
            assert_eq!(game.state_hash(), before, "the board does not change");
        }
    }

    #[test]
    fn an_extra_value_fails_and_keeps_the_board() {
        let db = spell_db(Effect::Draw(1.into()), None);
        let mut game = castable(&db, &[1, 2, 3], 6);
        let before = game.state_hash();
        // 1枚しか引かない指し手に2つの値を与える。
        game.give_values(vec![
            RandomValue::DeckCard {
                seat: Seat::First,
                card: CardId::new(1),
                state: None,
            },
            RandomValue::DeckCard {
                seat: Seat::First,
                card: CardId::new(2),
                state: None,
            },
        ]);
        assert_eq!(
            game.step(&db, Action::Play { hand: 0 }),
            Err(cardsim_core::ActionError::RandomValue)
        );
        assert_eq!(game.state_hash(), before);
    }

    #[test]
    fn a_step_without_a_random_takes_an_empty_value_list() {
        let db = db();
        let mut game = build_game(&db, [deck(1, 30), deck(1, 30)], 1);
        player_mut(&mut game, Seat::First).hand = vec![make_hand_card(900, 1)];
        game.give_values(Vec::new());
        game.step(&db, Action::Play { hand: 0 })
            .expect("playing a follower draws no value");
        assert_eq!(game.player(Seat::First).board.len(), 1);
    }

    /// 値の列が尽きたら、その最初の引きの候補を返す。盤面は変えず、返った候補をそれぞれ与えると選ばれるユニットが変わる。
    #[test]
    fn an_empty_value_list_returns_the_candidates_of_the_first_pick() {
        let db = spell_db(Effect::DestroyRandomEnemyFollowers(1.into()), None);
        let mut game = castable(&db, &[1, 2, 3], 4);
        enemy(
            &mut game,
            &[
                (500, 2, 5, cardsim_core::Keywords::NONE),
                (501, 3, 5, cardsim_core::Keywords::NONE),
            ],
        );
        let before = game.state_hash();
        game.give_values(Vec::new());
        let request = match game.step(&db, Action::Play { hand: 0 }) {
            Err(cardsim_core::ActionError::NeedsValue(request)) => request,
            other => panic!("the pick asks for a value: {other:?}"),
        };
        assert_eq!(request.class, cardsim_core::RandomClass::Public);
        assert_eq!(request.seat, Seat::First, "the active seat picks");
        let expected = [
            RandomValue::Unit {
                seat: Seat::Second,
                position: 0,
                card: CardId::new(2),
            },
            RandomValue::Unit {
                seat: Seat::Second,
                position: 1,
                card: CardId::new(3),
            },
        ];
        assert_eq!(
            request.candidates, expected,
            "the candidates are the enemy board in order"
        );
        assert_eq!(game.state_hash(), before, "the board does not change");
        // 候補をそれぞれ1つ与えると、その位置のユニットが破壊される。
        for (position, candidate) in expected.iter().enumerate() {
            let mut applied = game.clone();
            applied.give_values(vec![candidate.clone()]);
            applied
                .step(&db, Action::Play { hand: 0 })
                .expect("the candidate resolves the pick");
            let board = &applied.player(Seat::Second).board;
            assert_eq!(board.len(), 1, "one follower is destroyed");
            assert_eq!(
                board[0].card,
                CardId::new(if position == 0 { 3 } else { 2 }),
                "the candidate picks the other follower"
            );
        }
    }

    /// 2回引く指し手では、1つ目の値を決めないと2つ目の候補が決まらない。1つ目だけ与えると、2つ目の引きで止まってその候補を返す。
    #[test]
    fn the_second_draw_asks_for_its_own_candidates() {
        let db = spell_db(Effect::Draw(2.into()), None);
        let mut game = castable(&db, &[1, 2], 5);
        let before = game.state_hash();
        game.give_values(vec![RandomValue::DeckCard {
            seat: Seat::First,
            card: CardId::new(1),
            state: None,
        }]);
        let request = match game.step(&db, Action::Play { hand: 0 }) {
            Err(cardsim_core::ActionError::NeedsValue(request)) => request,
            other => panic!("the second draw asks for a value: {other:?}"),
        };
        assert_eq!(request.class, cardsim_core::RandomClass::Constrained);
        assert_eq!(request.seat, Seat::First);
        assert_eq!(
            request.candidates,
            [RandomValue::DeckCard {
                seat: Seat::First,
                card: CardId::new(2),
                state: None,
            }],
            "the candidates are the rest of the deck"
        );
        assert_eq!(game.state_hash(), before, "the board does not change");
    }

    /// 引きの要求は、起きた通しのターン番号と、山札の全部から引くだけの引きかを持つ。
    #[test]
    fn a_request_says_its_turn_and_whether_it_takes_the_whole_deck() {
        let request_of = |db: &CardDb, game: &mut Game, action: Action| {
            game.give_values(Vec::new());
            match game.step(db, action) {
                Err(cardsim_core::ActionError::NeedsValue(request)) => *request,
                other => panic!("the action asks for a value: {other:?}"),
            }
        };

        // 自分のターンの引き。山札の全部から1枚選ぶだけの引き。
        let db = spell_db(Effect::Draw(1.into()), None);
        let mut game = castable(&db, &[1, 2, 3], 1);
        let turn = game.turn;
        let request = request_of(&db, &mut game, Action::Play { hand: 0 });
        assert_eq!(request.turn, turn, "the draw happens in the current turn");
        assert_eq!(request.seat, Seat::First);
        assert!(request.any_deck_card, "a plain draw takes the whole deck");

        // 条件つきの引き。山札の全部から引く引きではない。
        let db = spell_db(Effect::DrawFiltered(CardFilter::ANY, 1), None);
        let mut game = castable(&db, &[1, 2, 3], 1);
        let turn = game.turn;
        let request = request_of(&db, &mut game, Action::Play { hand: 0 });
        assert_eq!(request.turn, turn);
        assert_eq!(request.seat, Seat::First);
        assert!(
            !request.any_deck_card,
            "a filtered draw does not take the whole deck"
        );

        // ターンを渡した後の相手の引き。相手のターンの番号になる。
        let db = spell_db(Effect::Draw(1.into()), None);
        let mut game = build_game(&db, [deck(1, 30), deck(1, 30)], 1);
        let turn = game.turn;
        let request = request_of(&db, &mut game, Action::EndTurn);
        assert_eq!(
            request.turn,
            turn + 1,
            "the enemy's turn start draw happens in the next turn"
        );
        assert_eq!(request.seat, Seat::Second);
        assert!(request.any_deck_card);
    }

    /// 先の引きで値が候補に無く、その値が後の引きで使われ、さらに後の引きで列が尽きたら、先に起きた失敗を返す。
    #[test]
    fn a_value_missing_from_the_first_pick_fails_before_a_later_draw_runs_out() {
        use cardsim_core::effect::Target;

        let two_options = || {
            vec![
                Effect::Damage(Target::EnemyLeader, 1.into()),
                Effect::Damage(Target::EnemyLeader, 2.into()),
            ]
        };
        let three_options = || {
            vec![
                Effect::Damage(Target::EnemyLeader, 1.into()),
                Effect::Damage(Target::EnemyLeader, 2.into()),
                Effect::Damage(Target::EnemyLeader, 3.into()),
            ]
        };
        // 2つから1つ選ぶ → 3つから1つ選ぶ → 山札から1枚引く。
        let db = spell_db(
            Effect::Seq(vec![
                Effect::RandomOptions(OptionReveal::Both, 1, two_options()),
                Effect::RandomOptions(OptionReveal::Both, 1, three_options()),
                Effect::Draw(1.into()),
            ]),
            None,
        );
        let deck_candidates = [
            RandomValue::DeckCard {
                seat: Seat::First,
                card: CardId::new(1),
                state: None,
            },
            RandomValue::DeckCard {
                seat: Seat::First,
                card: CardId::new(2),
                state: None,
            },
            RandomValue::DeckCard {
                seat: Seat::First,
                card: CardId::new(3),
                state: None,
            },
        ];

        // 1回目の引きの候補は `Choice(0)`・`Choice(1)` だけ。
        // `Choice(2)` は候補に無いので1回目で失敗し、列に残ったまま2回目の引きに使われ、3回目の引き（山札）で列が尽きる。
        // 返るのは、流れの中で先に起きた「候補に無い」の方。
        let mut missing = castable(&db, &[1, 2, 3], 1);
        let before = missing.state_hash();
        missing.give_values(vec![RandomValue::Choice(2)]);
        assert_eq!(
            missing.step(&db, Action::Play { hand: 0 }),
            Err(cardsim_core::ActionError::RandomValue),
            "the value missing from the first pick fails before the last draw runs out"
        );
        assert_eq!(missing.state_hash(), before, "the board does not change");

        // 1回目と2回目にそれぞれ候補の値を与えると、3回目の引き（山札）で列が尽きる。
        // この形で、上の指し手が3回目の引きまで進んでいることを確かめる。
        let mut control = castable(&db, &[1, 2, 3], 1);
        control.give_values(vec![RandomValue::Choice(0), RandomValue::Choice(2)]);
        let request = match control.step(&db, Action::Play { hand: 0 }) {
            Err(cardsim_core::ActionError::NeedsValue(request)) => request,
            other => panic!("the last draw asks for a value: {other:?}"),
        };
        assert_eq!(request.class, cardsim_core::RandomClass::Constrained);
        assert_eq!(request.seat, Seat::First);
        assert_eq!(
            request.candidates, deck_candidates,
            "the candidates are the three cards of the deck in order"
        );
        assert_eq!(control.state_hash(), before, "the board does not change");
    }

    /// 山札の候補は、同じカードが枚数だけ並ぶ。重なりが重みになる。
    #[test]
    fn the_draw_candidates_repeat_the_same_card() {
        let db = spell_db(Effect::Draw(1.into()), None);
        let mut game = castable(&db, &[1, 1, 2], 6);
        game.give_values(Vec::new());
        let request = match game.step(&db, Action::Play { hand: 0 }) {
            Err(cardsim_core::ActionError::NeedsValue(request)) => request,
            other => panic!("the draw asks for a value: {other:?}"),
        };
        let one = RandomValue::DeckCard {
            seat: Seat::First,
            card: CardId::new(1),
            state: None,
        };
        assert_eq!(
            request.candidates,
            [
                one.clone(),
                one,
                RandomValue::DeckCard {
                    seat: Seat::First,
                    card: CardId::new(2),
                    state: None,
                },
            ],
            "one candidate per card in the deck, duplicates included"
        );
    }

    #[test]
    fn a_pick_with_one_candidate_still_emits_a_value_and_stops_at_the_end() {
        // (card:10404110) と同じ形：相手のフォロワーかリーダーにランダムにダメージを5回。
        // 途中で候補が1つになっても5回ぶん値が出る。
        let db = spell_db(
            Effect::Repeat(
                5,
                Box::new(Effect::DamageRandom {
                    pool: RandomDamagePool::EnemyFollowersAndLeader,
                    amount: 1,
                }),
            ),
            None,
        );
        let mut game = castable(&db, &[1, 2, 3], 7);
        enemy(&mut game, &[(500, 2, 5, cardsim_core::Keywords::NONE)]);
        let (values, game) = replay_with_values(&game, &db, Action::Play { hand: 0 }, 7);
        assert_eq!(values.len(), 5, "one value for each of the five hits");
        assert!(
            game.player(Seat::Second).life < 20,
            "some damage reached the leader"
        );
        // 途中でフォロワーが死んで候補がリーダーだけになっても、残りの回の値は出る。
        let mut dying = castable(&db, &[1, 2, 3], 9);
        enemy(&mut dying, &[(501, 2, 1, cardsim_core::Keywords::NONE)]);
        let start = random_values(&dying).len();
        let unit = RandomValue::Unit {
            seat: Seat::Second,
            position: 0,
            card: CardId::new(2),
        };
        dying.give_values(vec![
            unit,
            RandomValue::Leader(Seat::Second),
            RandomValue::Leader(Seat::Second),
            RandomValue::Leader(Seat::Second),
            RandomValue::Leader(Seat::Second),
        ]);
        dying
            .step(&db, Action::Play { hand: 0 })
            .expect("the values replay the five hits");
        let values = &random_values(&dying)[start..];
        assert_eq!(values.len(), 5, "one value for each of the five hits");
        assert!(
            dying.player(Seat::Second).board.is_empty(),
            "the follower dies on the first hit"
        );
        assert_eq!(
            dying.player(Seat::Second).life,
            16,
            "the remaining four hits reach the leader"
        );
        // リーダーの体力が途中で0になれば、そこで値が止まる [rule:zones.leader-zero]。
        // 手で数えると、体力2のリーダーへの1ダメージが2回で、残りの3回ぶんの値は出ない。
        let mut lethal = castable(&db, &[1, 2, 3], 8);
        player_mut(&mut lethal, Seat::Second).life = 2;
        let (values, game) = replay_with_values(&lethal, &db, Action::Play { hand: 0 }, 8);
        assert_eq!(values.len(), 2, "the values stop at the end");
        assert!(
            values
                .iter()
                .all(|value| matches!(value, RandomValue::Leader(Seat::Second))),
            "the two values are the leader's damage: {values:?}"
        );
        assert!(game.is_over());
    }

    /// 候補が0なら乱数を引かず、値も積まない（何も起きない）。
    #[test]
    fn a_random_with_no_candidate_emits_no_value() {
        let db = spell_db(Effect::DestroyRandomEnemyFollowers(1.into()), None);
        let mut game = castable(&db, &[1, 2, 3], 5);
        let start = random_values(&game).len();
        game.step(&db, Action::Play { hand: 0 })
            .expect("nothing to destroy still resolves");
        assert_eq!(random_values(&game).len(), start, "no candidate, no value");
        assert!(game.player(Seat::Second).board.is_empty());
    }

    #[test]
    fn a_hand_pick_emits_its_position() {
        let db = spell_db(Effect::RandomHandToDeck(2), None);
        let mut game = castable(&db, &[1, 2, 3], 9);
        player_mut(&mut game, Seat::First).hand = vec![
            make_hand_card(900, SPELL),
            // カードIDの順と手札の並びを逆にし、位置を候補の並びで数える実装と見分ける。
            make_hand_card(901, 3),
            make_hand_card(902, 2),
            make_hand_card(903, 1),
        ];
        let start = super::random_classes(&game).len();
        let (values, game) = replay_with_values(&game, &db, Action::Play { hand: 0 }, 9);
        assert_eq!(values.len(), 2, "one value per returned card");
        assert!(
            super::random_classes(&game)[start..]
                .iter()
                .all(|&class| class == cardsim_core::RandomClass::Private),
            "the hand pick is private"
        );
        // 戻すカードは選び終えてから手札を抜けるので、どの値の位置もスペルをプレイした後の手札で数える。
        let hand = [3, 2, 1];
        let mut named = Vec::new();
        for value in &values {
            match value {
                RandomValue::HandCard {
                    seat,
                    position,
                    card,
                } => {
                    assert_eq!(*seat, Seat::First);
                    let at = usize::from(*position);
                    assert!(at < hand.len(), "{position}");
                    assert_eq!(
                        card.raw(),
                        hand[at],
                        "the value names the card at that position"
                    );
                    assert!(!named.contains(&at), "a card is picked twice");
                    named.push(at);
                }
                other => panic!("not a hand card: {other:?}"),
            }
        }
        let left: Vec<u32> = game
            .player(Seat::First)
            .hand
            .iter()
            .map(|card| card.card().raw())
            .collect();
        let kept: Vec<u32> = (0..hand.len())
            .filter(|at| !named.contains(at))
            .map(|at| hand[at])
            .collect();
        assert_eq!(left, kept, "the card the values did not name stays");
    }

    #[test]
    fn a_card_kind_pick_emits_the_card() {
        let db = spell_db(Effect::Reanimate(2), None);
        let mut game = castable(&db, &[1, 2, 3], 10);
        player_mut(&mut game, Seat::First).tally.destroyed_followers =
            vec![CardId::new(1), CardId::new(2)];
        let (values, game) = replay_with_values(&game, &db, Action::Play { hand: 0 }, 10);
        assert_eq!(values.len(), 1);
        assert!(
            matches!(values[0], RandomValue::Card(card) if card == CardId::new(1) || card == CardId::new(2))
        );
        assert_eq!(game.player(Seat::First).board.len(), 1);
    }

    /// 場のユニットを選ぶ値は、選んだ時点の場の位置（0から）を席とカードIDと一緒に持つ。
    #[test]
    fn a_unit_pick_emits_the_position_at_the_time() {
        let db = spell_db(Effect::DestroyRandomEnemyFollowers(1.into()), None);
        let mut game = castable(&db, &[1, 2, 3], 4);
        // 場の並びをカードIDの昇順と逆にする（カードIDが3、2の順）。
        enemy(
            &mut game,
            &[
                (500, 3, 5, cardsim_core::Keywords::NONE),
                (501, 2, 5, cardsim_core::Keywords::NONE),
            ],
        );
        let before: Vec<_> = game
            .player(Seat::Second)
            .board
            .iter()
            .map(|unit| (unit.id, unit.card))
            .collect();
        assert!(
            before[0].1 > before[1].1,
            "the board order and the card ID order are opposite"
        );
        // 場の位置1（card 2）を指す値。候補をカードID順に数えるとこの値は候補に無くなる。
        game.give_values(vec![RandomValue::Unit {
            seat: Seat::Second,
            position: 1,
            card: CardId::new(2),
        }]);
        let start = random_values(&game).len();
        game.step(&db, Action::Play { hand: 0 })
            .expect("the value names the unit at board position 1");
        let values = &random_values(&game)[start..];
        assert_eq!(values.len(), 1);
        let RandomValue::Unit {
            seat,
            position,
            card,
        } = values[0]
        else {
            panic!("not a unit: {:?}", values[0]);
        };
        assert_eq!(seat, Seat::Second);
        assert_eq!(position, 1, "the position is the board position");
        let (id, expected_card) = before[usize::from(position)];
        assert_eq!(card, expected_card);
        assert!(
            !game
                .player(Seat::Second)
                .board
                .iter()
                .any(|unit| unit.id == id),
            "the unit at the recorded position is the one that left"
        );
        assert!(
            game.player(Seat::Second)
                .board
                .iter()
                .any(|unit| unit.id == before[0].0),
            "the unit at board position 0 stays"
        );
    }

    #[test]
    fn a_transform_to_an_enemy_deck_copy_emits_a_card_kind() {
        // 山札の中から種類だけを選ぶ変身。値は DeckCard ではなく Card。
        let mut db = db();
        db.insert(CardDef {
            id: CardId::new(240),
            name: "transform into an enemy deck copy".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![
                Ability::new(Trigger::Spell, Effect::TransformChosenToEnemyDeckCopy(0))
                    .choose(cardsim_core::ChoiceFilter::AllyHandCard, 1),
            ],
            ..Default::default()
        });
        let mut game = build_game(&db, [deck(1, 30), deck(1, 30)], 3);
        set_deck(&mut game, Seat::Second, &[1, 2]);
        let me = player_mut(&mut game, Seat::First);
        me.hand = vec![make_hand_card(900, 240), make_hand_card(901, 1)];
        me.max_pp = 5;
        me.pp = 5;

        let (none, game) = replay_with_values(&game, &db, Action::Play { hand: 0 }, 3);
        assert!(none.is_empty(), "the play only starts the choice");
        let mut wrong = game.clone();
        wrong.give_values(vec![RandomValue::DeckCard {
            seat: Seat::Second,
            card: CardId::new(1),
            state: None,
        }]);
        assert_eq!(
            wrong.step(&db, Action::Choose(cardsim_core::Pick::Hand(0))),
            Err(cardsim_core::ActionError::RandomValue),
            "the effect takes a card kind, not a deck card"
        );
        let (values, game) =
            replay_with_values(&game, &db, Action::Choose(cardsim_core::Pick::Hand(0)), 3);
        assert_eq!(values.len(), 1);
        let RandomValue::Card(kind) = values[0] else {
            panic!("a card kind: {:?}", values[0]);
        };
        assert!(kind == CardId::new(1) || kind == CardId::new(2));
        assert_eq!(game.player(Seat::First).hand[0].card(), kind);
    }

    #[test]
    fn a_choice_emits_its_number() {
        let db = spell_db(
            Effect::RandomOptions(
                OptionReveal::Owner,
                1,
                vec![
                    Effect::Damage(cardsim_core::effect::Target::EnemyLeader, 1.into()),
                    Effect::Damage(cardsim_core::effect::Target::EnemyLeader, 2.into()),
                ],
            ),
            None,
        );
        // 選択肢0は1ダメージ、選択肢1は2ダメージ。値の番号と結果の対応を、番号ごとの期待値で確かめる。
        let mut seen = [false; 2];
        for seed in 0..20 {
            let game = castable(&db, &[1, 2, 3], seed);
            let (values, game) = replay_with_values(&game, &db, Action::Play { hand: 0 }, seed);
            let [RandomValue::Choice(choice)] = values.as_slice() else {
                panic!("seed {seed}: expected one choice, got {values:?}");
            };
            let choice = usize::from(*choice);
            let expected_life = match choice {
                0 => 19,
                1 => 18,
                other => panic!("seed {seed}: the choice {other} is out of range"),
            };
            assert_eq!(
                game.player(Seat::Second).life,
                expected_life,
                "seed {seed}: choice {choice}"
            );
            seen[choice] = true;
        }
        assert_eq!(seen, [true, true], "both choices occur");
    }

    /// 選択肢の結果を誰が知るかはカードで決まり、スクリプトが選ぶ [rule:visible.random-option] [rule:visible.random-option-hidden]。
    /// 記録の乱数の出来事の区分が、選んだ見え方に従う。
    #[test]
    fn option_reveal_decides_who_knows_the_pick() {
        use cardsim_core::effect::Target;
        use cardsim_core::{Event, RandomClass, SeatSet};

        fn choice_events(game: &Game) -> Vec<(RandomClass, SeatSet)> {
            game.trace()
                .expect("the game is sealed")
                .events()
                .filter_map(|event| match event {
                    Event::Random { class, value, .. }
                        if matches!(value.truth, RandomValue::Choice(_)) =>
                    {
                        Some((*class, value.known_to))
                    }
                    _ => None,
                })
                .collect()
        }
        let options = || {
            vec![
                Effect::Damage(Target::EnemyLeader, 1.into()),
                Effect::Damage(Target::EnemyLeader, 2.into()),
            ]
        };
        let spell = |effect: Effect| {
            let db = spell_db(effect, None);
            let mut game = castable(&db, &[1, 2, 3], 7);
            game.step(&db, Action::Play { hand: 0 })
                .expect("the spell resolves");
            choice_events(&game)
        };
        // `RandomUnusedOption` には、働いた選択肢を覚える元のカードが要る。フォロワーを場に出して働かせる。
        let unused = || {
            let mut db = db();
            db.insert(CardDef {
                id: CardId::new(104),
                name: "unused option follower".to_string(),
                kind: CardKind::Follower,
                cost: 1,
                atk: 1,
                life: 1,
                abilities: vec![Ability::new(
                    Trigger::Fanfare,
                    Effect::RandomUnusedOption(options()),
                )],
                ..Default::default()
            });
            let mut game = castable_spell(&db, 104, &[1, 2, 3], 7);
            game.step(&db, Action::Play { hand: 0 })
                .expect("the follower resolves");
            choice_events(&game)
        };

        assert_eq!(
            spell(Effect::RandomOptions(OptionReveal::Both, 1, options())),
            vec![(RandomClass::Public, SeatSet::ALL)],
            "both players know a visible pick"
        );
        assert_eq!(
            spell(Effect::RandomOptions(OptionReveal::Owner, 1, options())),
            vec![(RandomClass::Private, SeatSet::of(Seat::First))],
            "only the owner knows a hidden pick"
        );
        assert_eq!(
            unused(),
            vec![(RandomClass::Public, SeatSet::ALL)],
            "the worked option is always visible"
        );
    }

    /// `Owner` の選択肢が手札にキーワードを与えた出来事は、持ち主だけが知る [rule:visible.random-option-hidden] [rule:visible.hand-events]。
    /// `Both` の選択肢は同じ変化でも公開の出来事のまま。
    #[test]
    fn option_reveal_decides_whether_hand_changes_are_private_events() {
        use cardsim_core::effect::Target;
        use cardsim_core::{Event, Keywords, ReserveMutation};

        fn hand_keyword_events(game: &Game) -> (usize, usize) {
            let mut private = 0;
            let mut public = 0;
            for event in game.trace().expect("the game is sealed").events() {
                match event {
                    Event::Private { owner, event }
                        if matches!(
                            **event,
                            Event::Mutate {
                                op: ReserveMutation::GrantKeywords(_),
                                ..
                            }
                        ) =>
                    {
                        assert_eq!(*owner, Seat::First, "the owner knows the change");
                        private += 1;
                    }
                    Event::Mutate {
                        op: ReserveMutation::GrantKeywords(_),
                        ..
                    } => public += 1,
                    _ => {}
                }
            }
            (private, public)
        }

        let options = || {
            vec![
                Effect::Grant(Target::Added, Keywords::BANE.into()),
                Effect::Grant(Target::Added, Keywords::WARD.into()),
            ]
        };
        let effect = |reveal| {
            Effect::Seq(vec![
                Effect::AddToHand(CardId::new(1), 1.into()),
                Effect::RandomOptions(reveal, 1, options()),
            ])
        };

        let db = spell_db(effect(OptionReveal::Owner), None);
        let mut owner = castable(&db, &[1, 2, 3], 7);
        owner
            .step(&db, Action::Play { hand: 0 })
            .expect("the spell resolves");
        assert_eq!(
            hand_keyword_events(&owner),
            (1, 0),
            "the hidden choice's hand change is private"
        );
        // 選択肢の一覧は公開。選んだ結果は持ち主だけが知る。
        let hidden: Vec<_> = owner
            .trace()
            .expect("the game is sealed")
            .events()
            .filter_map(|event| match event {
                Event::HiddenOptions {
                    owner: who,
                    group,
                    n,
                    options,
                    ..
                } => Some((*who, *group, *n, options.len())),
                _ => None,
            })
            .collect();
        assert_eq!(hidden.len(), 1, "the options are recorded once");
        let (who, group, count, choices) = hidden[0];
        assert_eq!(who, Seat::First);
        assert_eq!(count, 1);
        assert_eq!(choices, 2, "the choices themselves are public");
        let events: Vec<&Event> = owner
            .trace()
            .expect("the game is sealed")
            .events()
            .collect();
        let options_at = events
            .iter()
            .position(|event| matches!(event, Event::HiddenOptions { .. }))
            .expect("the options are recorded");
        assert!(options_at > 0, "the options have a previous event");
        assert!(
            matches!(
                events[options_at - 1],
                Event::Gathered { group: at, .. } if *at == group
            ),
            "the target group is the event right before the options"
        );

        let db = spell_db(effect(OptionReveal::Both), None);
        let mut both = castable(&db, &[1, 2, 3], 7);
        both.step(&db, Action::Play { hand: 0 })
            .expect("the spell resolves");
        assert_eq!(
            hand_keyword_events(&both),
            (0, 1),
            "a visible choice's hand change is public"
        );
    }

    /// 見え方は乱数の値を変えない。同じ seed と同じ選択肢なら、`Both` と `Owner` は同じ番号を選ぶ。
    #[test]
    fn the_reveal_does_not_change_the_chosen_option() {
        use cardsim_core::effect::Target;

        let options = || {
            vec![
                Effect::Damage(Target::EnemyLeader, 1.into()),
                Effect::Damage(Target::EnemyLeader, 2.into()),
                Effect::Heal(Target::OwnLeader, 3.into()),
            ]
        };
        let mut db = spell_db(
            Effect::RandomOptions(OptionReveal::Both, 2, options()),
            None,
        );
        db.insert(CardDef {
            id: CardId::new(103),
            name: "owner reveal spell".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![Ability::new(
                Trigger::Spell,
                Effect::RandomOptions(OptionReveal::Owner, 2, options()),
            )],
            ..Default::default()
        });

        for seed in 0..24 {
            let mut both = castable_spell(&db, SPELL, &[1, 2, 3], seed);
            let both_start = random_values(&both).len();
            both.step(&db, Action::Play { hand: 0 }).expect("both");
            let mut owner = castable_spell(&db, 103, &[1, 2, 3], seed);
            let owner_start = random_values(&owner).len();
            owner.step(&db, Action::Play { hand: 0 }).expect("owner");
            let both_values = random_values(&both)[both_start..].to_vec();
            assert_eq!(both_values.len(), 2, "seed {seed}: two picks");
            assert_eq!(
                both_values,
                random_values(&owner)[owner_start..].to_vec(),
                "seed {seed}: the reveal does not change the values"
            );
        }
    }

    #[test]
    fn a_faith_split_emits_one_value_for_each_point() {
        const FAITH_SOURCE: u32 = 220;
        let mut db = db();
        db.insert(CardDef {
            id: CardId::new(FAITH_SOURCE),
            name: "belief test faith source".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            faith: Some(FaithDef {
                start: 3,
                gain: FaithGain::AllyEvolved,
            }),
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(SPELL),
            name: "split faith".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            faith_link: Some(CardId::new(FAITH_SOURCE)),
            abilities: vec![Ability::new(Trigger::Spell, Effect::SplitFaith)],
            ..Default::default()
        });
        let mut deck_cards = deck(1, 29);
        deck_cards.push(CardId::new(FAITH_SOURCE));
        let mut game = build_game(&db, [deck_cards.clone(), deck_cards], 12);
        let me = player_mut(&mut game, Seat::First);
        me.hand = vec![make_hand_card(900, SPELL)];
        me.max_pp = 5;
        me.pp = 5;
        assert_eq!(game.player(Seat::First).leader_area.faiths.len(), 1);
        let class_start = super::random_classes(&game).len();
        let (values, game) = replay_with_values(&game, &db, Action::Play { hand: 0 }, 12);
        assert_eq!(values.len(), 3, "one value for each faith point");
        assert_eq!(
            &super::random_classes(&game)[class_start..],
            &[cardsim_core::RandomClass::Public; 3],
            "the faith split is public"
        );
        assert!(
            values
                .iter()
                .all(|value| matches!(value, RandomValue::Faith(0..=2)))
        );
    }

    #[test]
    fn a_deck_out_emits_the_card_it_draws() {
        let db = spell_db(Effect::Draw(1.into()), None);
        let mut game = castable(&db, &[1, 2, 3], 13);
        player_mut(&mut game, Seat::First).deck.clear();
        let (values, game) = replay_with_values(&game, &db, Action::Play { hand: 0 }, 13);
        assert_eq!(
            values,
            vec![RandomValue::DeckOut {
                seat: Seat::First,
                bottom: cardsim_core::DeckBottom::Reaper
            }]
        );
        assert_eq!(
            game.phase,
            cardsim_core::Phase::Over(cardsim_core::Outcome::Win(Seat::Second))
        );

        // 勝利のカードを持つデッキ切れは勝ち。
        let mut game = castable(&db, &[1, 2, 3], 14);
        player_mut(&mut game, Seat::First).deck_bottom = cardsim_core::DeckBottom::Victory;
        player_mut(&mut game, Seat::First).deck.clear();
        let (values, game) = replay_with_values(&game, &db, Action::Play { hand: 0 }, 14);
        assert_eq!(
            values,
            vec![RandomValue::DeckOut {
                seat: Seat::First,
                bottom: cardsim_core::DeckBottom::Victory
            }]
        );
        assert_eq!(
            game.phase,
            cardsim_core::Phase::Over(cardsim_core::Outcome::Win(Seat::First))
        );
    }

    #[test]
    fn a_deck_out_value_of_another_kind_is_refused() {
        let db = spell_db(Effect::Draw(1.into()), None);
        for (bottom, given) in [
            (
                cardsim_core::DeckBottom::Reaper,
                cardsim_core::DeckBottom::Victory,
            ),
            (
                cardsim_core::DeckBottom::Victory,
                cardsim_core::DeckBottom::Reaper,
            ),
        ] {
            let mut game = castable(&db, &[1, 2, 3], 15);
            let me = player_mut(&mut game, Seat::First);
            me.deck.clear();
            me.deck_bottom = bottom;
            let before = game.state_hash();
            game.give_values(vec![RandomValue::DeckOut {
                seat: Seat::First,
                bottom: given,
            }]);
            assert_eq!(
                game.step(&db, Action::Play { hand: 0 }),
                Err(cardsim_core::ActionError::RandomValue),
                "the recorded deck-out kind does not match the deck bottom"
            );
            assert_eq!(game.state_hash(), before);
        }
    }

    #[test]
    fn identical_cards_replay_to_the_same_instances() {
        // 山札を同じカードだけにすると、引くカードの値がすべて同じになる。
        // 値で流し直しても乱数で流した対局と同じ個体を引く（盤面のハッシュが一致する）。
        let db = db();
        let decks = [deck(1, 40), deck(1, 40)];
        let mut actual = Game::new(&db, decks.clone(), 7).expect("valid decks");
        let opening = random_values(&actual);
        let mut replay =
            Game::new_with_values(&db, decks.clone(), opening).expect("the opening values");
        assert_eq!(
            replay.state_hash(),
            actual.state_hash(),
            "the opening draws the same cards"
        );
        assert_eq!(
            replay.player(Seat::First).hand,
            actual.player(Seat::First).hand,
            "the opening draws the same instances"
        );
        fn replay_step(actual: &mut Game, replay: &mut Game, db: &CardDb, action: Action) {
            let start = random_values(actual).len();
            actual.step(db, action).expect("the action succeeds");
            let values = random_values(actual)[start..].to_vec();
            replay.give_values(values);
            replay
                .step(db, action)
                .expect("the values replay the action");
            assert_eq!(
                replay.state_hash(),
                actual.state_hash(),
                "the draws take the same cards"
            );
        }
        replay_step(&mut actual, &mut replay, &db, Action::Mulligan { swap: 0 });
        replay_step(&mut actual, &mut replay, &db, Action::Mulligan { swap: 0 });
        for _ in 0..10 {
            if actual.is_over() {
                break;
            }
            replay_step(&mut actual, &mut replay, &db, Action::EndTurn);
        }
    }

    #[test]
    fn a_draw_from_identical_cards_takes_the_same_instance_when_replayed() {
        let db = spell_db(Effect::Draw(1.into()), None);
        for seed in 1..=20 {
            let game = castable(&db, &[1, 1], seed);
            replay_with_values(&game, &db, Action::Play { hand: 0 }, seed);
        }
    }

    mod dedupe {
        use super::state;
        use crate::cards::primitives::SPELL;
        use crate::common::*;

        use cardsim_core::{
            Ability, Action, CardDb, CardDef, CardId, CardKind, Effect, RandomValue,
            ReserveMutation, ReserveZone, Seat, Timed, Trigger,
        };

        /// カードIDの違うフォロワー2枚と、スペル。
        fn db() -> CardDb {
            let mut db = crate::common::db();
            for (id, cost) in [(230, 1), (231, 2)] {
                db.insert(CardDef {
                    id: CardId::new(id),
                    name: format!("dupe test follower {id}"),
                    kind: CardKind::Follower,
                    cost,
                    atk: 1,
                    life: 1,
                    ..Default::default()
                });
            }
            db.insert(CardDef {
                id: CardId::new(SPELL),
                name: "dedupe probe".to_string(),
                kind: CardKind::Spell,
                cost: 1,
                abilities: vec![Ability::new(Trigger::Spell, Effect::DedupeDeck)],
                ..Default::default()
            });
            db
        }

        fn game(seed: u64) -> cardsim_core::Game {
            let db = db();
            let mut game = build_game(&db, [deck(1, 30), deck(1, 30)], seed);
            set_deck(&mut game, Seat::First, &[230, 231]);
            let me = player_mut(&mut game, Seat::First);
            me.hand = vec![make_hand_card(900, SPELL)];
            me.max_pp = 5;
            me.pp = 5;
            game
        }

        /// カードIDが違えば、別のカードとしてどちらも残り、乱数を引かない。
        #[test]
        fn different_cards_are_both_kept_without_a_value() {
            let db = db();
            let mut game = game(1);
            let start = game.trace().unwrap().len();
            game.step(&db, Action::Play { hand: 0 }).unwrap();
            let mut kept: Vec<u32> = game
                .player(Seat::First)
                .deck
                .iter()
                .map(|card| card.card().raw())
                .collect();
            kept.sort_unstable();
            assert_eq!(kept, vec![230, 231], "both cards are kept");
            let values: Vec<RandomValue> = game
                .trace()
                .unwrap()
                .events()
                .skip(start)
                .filter_map(|event| match event {
                    cardsim_core::Event::Random { value, .. } => Some(value.truth.clone()),
                    _ => None,
                })
                .collect();
            assert!(values.is_empty(), "no value when no group has two cards");
        }

        /// カードIDも状態も同じなら、乱数値を記録せず個体IDが最小のカードを残す。
        #[test]
        fn the_same_card_and_state_keeps_one_without_a_value() {
            let db = db();
            let mut game = game(4);
            set_deck(&mut game, Seat::First, &[230, 230]);
            let ids: Vec<_> = player_mut(&mut game, Seat::First)
                .deck
                .iter()
                .map(|c| c.id)
                .collect();
            let plain_id = ids[0].min(ids[1]);
            let start = game.trace().unwrap().len();
            game.step(&db, Action::Play { hand: 0 }).unwrap();
            assert_eq!(game.player(Seat::First).deck.len(), 1);
            assert_eq!(game.player(Seat::First).deck[0].id, plain_id);
            let values: Vec<RandomValue> = game
                .trace()
                .unwrap()
                .events()
                .skip(start)
                .filter_map(|event| match event {
                    cardsim_core::Event::Random { value, .. } => Some(value.truth.clone()),
                    _ => None,
                })
                .collect();
            assert!(
                values.is_empty(),
                "no value when the cards and the states are the same"
            );
        }

        /// 同じカードIDで状態の違う2枚のうち、どちらが残るかは乱数の種によって変わる。
        #[test]
        fn different_seeds_can_keep_either_state_of_the_same_card() {
            let db = db();
            let mut kept = [false; 2];
            for seed in 0..40 {
                let mut game = game(seed);
                set_deck(&mut game, Seat::First, &[230, 230]);
                player_mut(&mut game, Seat::First).deck[1].state_mut().cost =
                    cardsim_core::Timed::settled(2);
                game.step(&db, Action::Play { hand: 0 }).unwrap();
                match game.player(Seat::First).deck[0].state().cost.permanent() {
                    0 => kept[0] = true,
                    2 => kept[1] = true,
                    other => panic!("unexpected cost change {other}"),
                }
            }
            assert_eq!(kept, [true, true], "both states can be kept");
        }

        #[test]
        fn a_different_state_emits_one_value_and_can_be_given() {
            let db = db();
            let mut game = game(2);
            set_deck(&mut game, Seat::First, &[230, 230]);
            let plain_id = player_mut(&mut game, Seat::First).deck[0].id;
            let changed_id = player_mut(&mut game, Seat::First).deck[1].id;
            player_mut(&mut game, Seat::First).deck[1].state_mut().cost =
                cardsim_core::Timed::settled(2);
            // 乱数で選んだ値を積む。
            let start = game.trace().unwrap().len();
            let mut actual = game.clone();
            actual.step(&db, Action::Play { hand: 0 }).unwrap();
            let value = actual
                .trace()
                .unwrap()
                .events()
                .skip(start)
                .find_map(|event| match event {
                    cardsim_core::Event::Random { value, .. } => Some(value.truth.clone()),
                    _ => None,
                })
                .expect("one value");
            assert!(
                matches!(
                    &value,
                    RandomValue::DeckCard { card, state, .. }
                        if *card == CardId::new(230)
                            && (state.is_none()
                                || state.as_ref().is_some_and(|state| state.cost.permanent() == 2))
                ),
                "the value names the card and its state: {value:?}"
            );
            // 与えた値でどちらを残すかを選べる。
            let mut keep_plain = game.clone();
            keep_plain.give_values(vec![RandomValue::DeckCard {
                seat: Seat::First,
                card: CardId::new(230),
                state: None,
            }]);
            keep_plain.step(&db, Action::Play { hand: 0 }).unwrap();
            assert_eq!(
                keep_plain.player(Seat::First).deck[0].id,
                plain_id,
                "the plain card is kept"
            );
            let mut keep_changed = game.clone();
            keep_changed.give_values(vec![RandomValue::DeckCard {
                seat: Seat::First,
                card: CardId::new(230),
                state: state(|state| state.cost = cardsim_core::Timed::settled(2)),
            }]);
            keep_changed.step(&db, Action::Play { hand: 0 }).unwrap();
            assert_eq!(
                keep_changed.player(Seat::First).deck[0].id,
                changed_id,
                "the changed card is kept"
            );
            assert_eq!(
                keep_changed.player(Seat::First).deck[0]
                    .state()
                    .cost
                    .permanent(),
                2
            );
        }

        /// 期限の席だけが違う2枚は別の状態なので、重複を1枚にするときに乱数で選ぶ。
        #[test]
        fn cards_that_differ_only_in_the_expiry_seat_are_different() {
            let db = db();
            let mut game = game(5);
            set_deck(&mut game, Seat::First, &[230, 230]);
            let mut first = Timed::settled(0);
            first.grant(Seat::First, -1, 0);
            let mut second = Timed::settled(0);
            second.grant(Seat::Second, -1, 0);
            let me = player_mut(&mut game, Seat::First);
            me.deck[0].state_mut().cost = first;
            me.deck[1].state_mut().cost = second;
            let start = game.trace().unwrap().len();
            game.step(&db, Action::Play { hand: 0 }).unwrap();
            assert_eq!(game.player(Seat::First).deck.len(), 1, "one per name");
            let values: Vec<RandomValue> = game
                .trace()
                .unwrap()
                .events()
                .skip(start)
                .filter_map(|event| match event {
                    cardsim_core::Event::Random { value, .. } => Some(value.truth.clone()),
                    _ => None,
                })
                .collect();
            assert_eq!(values.len(), 1, "the different states draw a value");
        }

        /// 加算と指定のどちらでコストが変わっても、`Timed` が等しければ乱数は引かない。
        #[test]
        fn cards_with_the_same_timed_cost_from_different_causes_are_the_same() {
            let db = db();
            let mut game = game(6);
            set_deck(&mut game, Seat::First, &[230, 230]);
            let me = player_mut(&mut game, Seat::First);
            me.deck[0].apply_mutation(
                &db,
                ReserveZone::Deck,
                &ReserveMutation::SetCostUntil {
                    n: 0,
                    seat: Seat::First,
                },
            );
            me.deck[1].apply_mutation(
                &db,
                ReserveZone::Deck,
                &ReserveMutation::AddCostUntil {
                    n: -1,
                    seat: Seat::First,
                },
            );
            assert_eq!(me.deck[0].state(), me.deck[1].state());
            let plain_id = me.deck[0].id.min(me.deck[1].id);
            let start = game.trace().unwrap().len();
            game.step(&db, Action::Play { hand: 0 }).unwrap();
            assert_eq!(game.player(Seat::First).deck.len(), 1, "one per name");
            assert_eq!(game.player(Seat::First).deck[0].id, plain_id);
            let values = game
                .trace()
                .unwrap()
                .events()
                .skip(start)
                .filter(|event| matches!(event, cardsim_core::Event::Random { .. }))
                .count();
            assert_eq!(values, 0, "the same states draw no value");
        }

        /// 期限切れで2枚の状態が等しくなれば乱数は引かない。
        #[test]
        fn cards_that_become_equal_after_expiry_are_the_same() {
            let db = db();
            let mut game = game(7);
            set_deck(&mut game, Seat::First, &[230, 230]);
            let me = player_mut(&mut game, Seat::First);
            let mut first = Timed::settled(0);
            first.grant(Seat::First, -1, 0);
            let mut second = Timed::settled(0);
            second.grant(Seat::Second, -1, 0);
            me.deck[0].state_mut().cost = first;
            me.deck[1].state_mut().cost = second;
            me.deck[0].apply_mutation(
                &db,
                ReserveZone::Deck,
                &ReserveMutation::Expire { seat: Seat::First },
            );
            me.deck[1].apply_mutation(
                &db,
                ReserveZone::Deck,
                &ReserveMutation::Expire { seat: Seat::Second },
            );
            assert_eq!(me.deck[0].state(), me.deck[1].state());
            let plain_id = me.deck[0].id.min(me.deck[1].id);
            let start = game.trace().unwrap().len();
            game.step(&db, Action::Play { hand: 0 }).unwrap();
            assert_eq!(game.player(Seat::First).deck.len(), 1, "one per name");
            assert_eq!(game.player(Seat::First).deck[0].id, plain_id);
            let values = game
                .trace()
                .unwrap()
                .events()
                .skip(start)
                .filter(|event| matches!(event, cardsim_core::Event::Random { .. }))
                .count();
            assert_eq!(values, 0, "the equal states draw no value");
        }

        #[test]
        fn a_kept_identical_card_does_not_depend_on_the_vector_order() {
            let db = db();
            let mut game = game(3);
            // 同じカードID・同じ状態の2枚と、状態の違う1枚。中身が同じ2枚は個体IDで決める。
            set_deck(&mut game, Seat::First, &[230, 230, 230]);
            player_mut(&mut game, Seat::First).deck[2].state_mut().cost =
                cardsim_core::Timed::settled(2);
            let ids: Vec<_> = player_mut(&mut game, Seat::First)
                .deck
                .iter()
                .map(|c| c.id)
                .collect();
            let plain_id = ids[0].min(ids[1]);
            let value = RandomValue::DeckCard {
                seat: Seat::First,
                card: CardId::new(230),
                state: None,
            };
            let keep = |reverse: bool| {
                let mut g = game.clone();
                if reverse {
                    let cards: Vec<_> = player_mut(&mut g, Seat::First)
                        .deck
                        .iter()
                        .rev()
                        .cloned()
                        .collect();
                    player_mut(&mut g, Seat::First).deck = cards.into();
                }
                g.give_values(vec![value.clone()]);
                g.step(&db, Action::Play { hand: 0 }).unwrap();
                g
            };
            let a = keep(false);
            let b = keep(true);
            assert_eq!(a.player(Seat::First).deck.len(), 1);
            assert_eq!(
                a.player(Seat::First).deck[0].id,
                plain_id,
                "the smallest id of the identical cards is kept"
            );
            assert_eq!(
                a.player(Seat::First).deck[0].id,
                b.player(Seat::First).deck[0].id,
                "the vector order decides nothing"
            );
            assert_eq!(a.state_hash(), b.state_hash());
        }
    }
}

/// 両方の場を合わせて攻撃力が最大のフォロワーから無作為に選ぶ [rule:random.highest-attack-both]。
mod highest_attack_on_both_boards {
    use crate::cards::builders::*;
    use cardsim_core::effect::Target;
    use cardsim_core::{Effect, Seat};

    const BOLT: u32 = 550;

    #[test]
    fn only_the_strongest_of_both_boards_can_be_chosen() {
        let db = db_with([spell(
            BOLT,
            Effect::Damage(Target::RandomMaxAtkFollowers(1), 9.into()),
        )]);
        let mut hit = std::collections::BTreeSet::new();
        for seed in 0..60 {
            let mut g = setup_seeded(&db, &[BOLT], seed);
            player_mut(&mut g, Seat::First).board = vec![unit(600, 1, 3, 1), unit(601, 1, 5, 1)];
            player_mut(&mut g, Seat::Second).board = vec![unit(602, 1, 5, 1), unit(603, 1, 5, 1)];
            play(&mut g, &db, 0);
            let left: Vec<u32> = [Seat::First, Seat::Second]
                .iter()
                .flat_map(|&s| g.player(s).board.iter().map(|u| u.id.0))
                .collect();
            assert_eq!(left.len(), 3, "one is destroyed");
            let gone: Vec<u32> = [600, 601, 602, 603]
                .into_iter()
                .filter(|&n| !left.contains(&test_id(n).0))
                .collect();
            hit.insert(gone[0]);
        }
        assert_eq!(hit.into_iter().collect::<Vec<_>>(), [601, 602, 603]);
    }

    #[test]
    fn nothing_happens_without_followers() {
        let db = db_with([spell(
            BOLT,
            Effect::Damage(Target::RandomMaxAtkFollowers(1), 9.into()),
        )]);
        let mut g = setup(&db, &[BOLT]);
        play(&mut g, &db, 0);
        assert_eq!(g.player(Seat::First).life, 20);
        assert_eq!(g.player(Seat::Second).life, 20);
    }
}
