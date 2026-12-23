//! コスト [rule:cost.halve-deck] ほか。

mod deck_changes {
    use crate::cards::deck_changes::*;

    use cardsim_core::{Action, CardId, Pick, Seat};

    // デッキのコストを半分にする効果は、その時点でデッキにあるカードにだけ働き、後から手札からデッキに戻したカードは半分にならない [rule:cost.halve-deck] 《FAQ:zwgbp__vnn》。
    #[test]
    fn cards_put_into_the_deck_after_a_halving_are_not_halved() {
        let db = deck_db();
        let mut g = setup(&db, &[HALVE, TO_DECK]);
        set_deck(&mut g, Seat::First, &[BIG7]);
        player_mut(&mut g, Seat::First)
            .hand
            .push(make_hand_card(950, BIG7));

        play(&mut g, &db, 0);
        assert_eq!(deck_costs(&db, &g, Seat::First), vec![(BIG7, 4)]);

        // 半分にした後で、半分にしていないコスト7のカードをデッキに戻す。
        play(&mut g, &db, 0);
        g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();

        // 両方を引く：デッキにあったカードは半分、戻したカードは半分でない。
        let me = player_mut(&mut g, Seat::First);
        me.hand.clear();
        let mut costs: Vec<u8> = Vec::new();
        for _ in 0..2 {
            end_turns(&mut g, &db, 2);
            let h = &g.player(Seat::First).hand[0];
            assert_eq!(h.card(), CardId::new(BIG7));
            costs.push(h.cost(db.get(h.card())));
            player_mut(&mut g, Seat::First).hand.clear();
        }
        costs.sort_unstable();
        assert_eq!(costs, vec![4, 7], "only the card in the deck was halved");
    }

    // 2回働けば、半分にしたコストをもう一度半分にする（7 → 4 → 2） [rule:cost.halve-deck]。
    // 1回目と2回目の間に戻したカードは1回だけ半分になる。
    // デッキのコストを半分にするたびに端数を切り上げる [rule:cost.halve-deck-round-up]。
    #[test]
    fn two_halvings_apply_to_the_cards_in_the_deck_each_time() {
        let db = deck_db();
        let mut g = setup(&db, &[HALVE, TO_DECK, HALVE]);
        set_deck(&mut g, Seat::First, &[BIG7]);
        player_mut(&mut g, Seat::First)
            .hand
            .push(make_hand_card(950, BIG7));

        play(&mut g, &db, 0); // 1回目の半分：7 → 4
        assert_eq!(deck_costs(&db, &g, Seat::First), vec![(BIG7, 4)]);

        play(&mut g, &db, 0); // 半分にしていないカードを戻す
        g.step(&db, Action::Choose(Pick::Hand(1))).unwrap();
        assert_eq!(deck_costs(&db, &g, Seat::First), vec![(BIG7, 4), (BIG7, 7)]);

        play(&mut g, &db, 0); // 2回目の半分：4 → 2、7 → 4
        let mut costs: Vec<u8> = deck_costs(&db, &g, Seat::First)
            .into_iter()
            .map(|(_, c)| c)
            .collect();
        costs.sort_unstable();
        assert_eq!(costs, vec![2, 4]);
    }

    // 「ターン終了まで」のコスト変化もデッキの中で切れる [rule:stats.until-turn-end] 《カードQ&A:90044310》。
    // ターンをまたいで引くと元のコストに戻っている。
    #[test]
    fn until_end_of_turn_cost_changes_expire_in_the_deck() {
        let db = deck_db();
        let mut g = setup(&db, &[CHEAPEN, TO_DECK]);
        player_mut(&mut g, Seat::First).deck.clear();
        player_mut(&mut g, Seat::First)
            .hand
            .push(make_hand_card(950, BIG7));

        play(&mut g, &db, 0);
        g.step(&db, Action::Choose(Pick::Hand(1))).unwrap();
        play(&mut g, &db, 0); // デッキに戻しても、このターンの間はコスト5のまま
        g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
        assert_eq!(
            deck_costs(&db, &g, Seat::First),
            vec![(BIG7, 5)],
            "7 - 2 while the turn goes on"
        );

        end_turns(&mut g, &db, 2);
        let h = &g.player(Seat::First).hand[0];
        assert_eq!(
            h.state().cost,
            cardsim_core::Timed::settled(0),
            "ended with the turn"
        );
        assert_eq!(h.cost(db.get(h.card())), 7);
    }
}

mod target_ranges {
    use crate::cards::target_ranges::*;

    use cardsim_core::{Action, Game, Seat};

    // ----- 相手の手札すべて（相手のターン終了まで） ---------------------

    // 相手の手札のコスト上昇は相手のターンの間も続き、相手のターン終了時に戻る [rule:cost.opponent-hand-until-their-end]。
    #[test]
    fn the_enemy_hand_costs_rise_until_the_end_of_the_opponents_turn() {
        let db = target_ranges_db();
        let mut g = start(&db, &[ICE_BREATH, 1, 2, 3]);
        player_mut(&mut g, Seat::Second).hand =
            vec![make_hand_card(400, 2), make_hand_card(401, 8)];
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        let cost = |g: &Game, i: usize| {
            let h = &g.player(Seat::Second).hand[i];
            h.cost(db.get(h.card()))
        };
        assert_eq!(
            (cost(&g, 0), cost(&g, 1)),
            (3, 2),
            "every opponent hand card +1"
        );
        // 自分のターンが終わっても+1のまま（相手のターンの間ずっと）。
        end_turns(&mut g, &db, 1);
        assert_eq!(
            (cost(&g, 0), cost(&g, 1)),
            (3, 2),
            "+1 during the opponent's turn"
        );
        // 相手のターンが終わると戻る。
        end_turns(&mut g, &db, 1);
        assert_eq!(
            (cost(&g, 0), cost(&g, 1)),
            (2, 1),
            "until the end of the opponent's turn"
        );
    }

    // デッキに戻したカードの中でも、コスト上昇は相手のターン終了まで続く [rule:cost.opponent-hand-until-their-end]。
    #[test]
    fn the_opponent_turn_cost_change_stays_on_a_card_returned_to_the_deck() {
        // 《カードQ&A:90044310》：手札からデッキに戻したカードのコストは+1のままで、相手のターン終了時に戻る。
        // 相手は相手のターン開始時に1枚引くので、戻したカードはデッキから手札へ移りうる。手札でもデッキでも同じコストであることを確かめる。
        let db = target_ranges_db();
        let mut g = start(&db, &[ICE_BREATH, 1, 2, 3]);
        player_mut(&mut g, Seat::Second).hand = vec![make_hand_card(400, 2)];
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        let moved = player_mut(&mut g, Seat::Second).hand.remove(0);
        player_mut(&mut g, Seat::Second).deck.push(moved);
        let cost = |g: &Game| {
            let p = g.player(Seat::Second);
            let c = p
                .hand
                .iter()
                .chain(p.deck.iter())
                .find(|h| h.id == test_id(400))
                .expect("the card is in the deck or in the hand");
            c.raw_cost(db.get(c.card()))
        };
        assert_eq!(cost(&g), 3, "+1 in the deck too");
        end_turns(&mut g, &db, 2);
        assert_eq!(cost(&g), 2, "back at the end of the opponent's turn");
    }
}

mod deck_cards {
    use crate::cards::deck_cards::*;

    use cardsim_core::{Action, Seat};

    // ----- デッキのコストを ±nする -------------------------------------

    #[test]
    fn a_deck_cost_change_lands_on_the_current_cost_in_order() {
        // コストの変更はその時点のコストに働く。半分にする前と後では結果が違う [rule:cost.deck-mod-and-halve]。
        // 5 →（半分）3 →（-3）0
        let db = deck_cards_db();
        let mut g = start(&db, &[HALVER, LEO], &[FOLLOWER_5]);
        g.step(&db, Action::Play { hand: 0 }).expect("halve");
        assert_eq!(deck_costs(&g, &db), vec![3], "5 halved is 3");
        g.step(&db, Action::Play { hand: 0 }).expect("play leo");
        assert_eq!(deck_costs(&g, &db), vec![0], "3 minus 3 is 0");
        // 5 →（-3）2 →（半分）1
        let mut g = start(&db, &[LEO, HALVER], &[FOLLOWER_5]);
        g.step(&db, Action::Play { hand: 0 }).expect("play leo");
        assert_eq!(deck_costs(&g, &db), vec![2], "5 minus 3 is 2");
        g.step(&db, Action::Play { hand: 0 }).expect("halve");
        assert_eq!(deck_costs(&g, &db), vec![1], "2 halved is 1");
    }

    #[test]
    fn a_deck_cost_change_leaves_spells_and_later_cards_alone() {
        // その時点でデッキにあるカードだけに働く [rule:cost.halve-deck]。
        let db = deck_cards_db();
        let mut g = start(&db, &[LEO, SPELL_SIX], &[FOLLOWER_5, SPELL_SIX]);
        g.step(&db, Action::Play { hand: 0 }).expect("play leo");
        assert_eq!(deck_costs(&g, &db), vec![2, 6], "only followers -3");
        // 後からデッキに戻したカードは下がらない。
        let card = deck_card(&mut g, FOLLOWER_5);
        player_mut(&mut g, Seat::First).deck.push(card);
        assert_eq!(
            deck_costs(&g, &db),
            vec![2, 6, 5],
            "a card put in later is neither halved nor lowered"
        );
    }

    #[test]
    fn a_food_cost_filter_sees_the_cost_the_deck_has_now() {
        // デッキのカードのコストの条件は、デッキでの現在のコストで判定する [rule:deck-to-board.current-cost]。
        // (card:10334120)でフォロワーが5 → 2になった後、コスト2で引ける（【コンボ】= 2）。
        let db = deck_cards_db();
        let mut g = start(
            &db,
            &[LEO, SPELL_SIX, GRASSHOPPER],
            &[FOLLOWER_5, SPELL_SIX],
        );
        g.step(&db, Action::Play { hand: 0 }).expect("play leo");
        assert_eq!(deck_costs(&g, &db), vec![2, 6]);
        player_mut(&mut g, Seat::First).pp = 10;
        player_mut(&mut g, Seat::First).combo = 0;
        g.step(&db, Action::Play { hand: 0 }).expect("play a spell");
        g.step(&db, Action::Play { hand: 0 })
            .expect("play grasshopper");
        assert_eq!(g.player(Seat::First).combo, 2);
        assert_eq!(
            hand_cards(&g, Seat::First).last().copied(),
            Some(FOLLOWER_5),
            "drawable since it is 2 in the deck (not the printed 5)"
        );
    }
}

mod splits_and_transforms {
    use crate::cards::splits_and_transforms::*;

    use cardsim_core::{Action, CardId, Seat};

    #[test]
    fn leo_lowers_every_follower_in_the_deck_by_three() {
        // (card:10334120)：デッキにあるフォロワー全部のコストを3下げる。
        // その時点でデッキにあるカードだけに働く [rule:cost.deck-mod-and-halve]。スペルは変わらない。
        let db = splits_and_transforms_db();
        let mut g = start(&db, &[LEO, SPELL_ONE, SPELL_TWO]);
        set_deck(&mut g, Seat::First, &[COST_FIVE, COST_ONE, SPELL_ONE]);
        g.step(&db, Action::Play { hand: 0 }).expect("play leo");
        let me = g.player(Seat::First);
        let costs: Vec<u8> = me
            .deck
            .iter()
            .map(|h| cardsim_core::state::deck_card_cost(h, db.get(h.card())))
            .collect();
        assert_eq!(costs, vec![2, 0, 1], "only followers -3 (stops at 0)");
    }

    #[test]
    fn a_deck_cost_change_stays_with_the_card_when_it_is_drawn() {
        // デッキで下がったコストは、引いた後も（場に出しても）そのまま [rule:cost.deck-mod-and-halve]。
        let db = splits_and_transforms_db();
        let mut g = start(&db, &[LEO]);
        set_deck(&mut g, Seat::First, &[COST_FIVE]);
        g.step(&db, Action::Play { hand: 0 }).expect("play leo");
        // デッキの1枚（5 - 3 = 2）を引く。
        let me = player_mut(&mut g, Seat::First);
        me.hand = vec![make_hand_card(300, DRAW_ONE)];
        g.step(&db, Action::Play { hand: 0 }).expect("draw one");
        let me = g.player(Seat::First);
        let drawn = me
            .hand
            .iter()
            .find(|h| h.card() == CardId::new(COST_FIVE))
            .expect("the drawn follower");
        assert_eq!(
            drawn.cost(db.get(CardId::new(COST_FIVE))),
            2,
            "the -3 from the deck stays in the hand"
        );
    }
}
mod temporary {
    use crate::cards::rulings::*;

    use cardsim_core::{Action, CardId, Pick, Seat};

    /// ターンが終わるまでのコストの変更は、期限が来るとその分だけ戻る。その後に受けた±mは残る [rule:cost.temp-set-then-mod]。
    #[test]
    fn a_temporary_cost_goes_back_and_keeps_the_later_change() {
        let db = faq_db();
        let mut g = setup(&db, &[SET_COST_UNTIL_END, RAISE_HAND_COST]);
        player_mut(&mut g, Seat::First)
            .hand
            .push(make_hand_card(951, 11));
        play(&mut g, &db, 0);
        g.step(&db, Action::Choose(Pick::Hand(1))).unwrap();
        let cost = |g: &cardsim_core::Game| {
            let hand = &g.player(Seat::First).hand;
            let at = hand
                .iter()
                .position(|h| h.card() == CardId::new(11))
                .expect("the card stays in the hand");
            hand[at].cost(db.get(CardId::new(11)))
        };
        assert_eq!(cost(&g), 1, "set to 1 until the turn ends");
        play(&mut g, &db, 0);
        g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
        assert_eq!(cost(&g), 3, "the +2 lands on the temporary cost");
        g.step(&db, Action::EndTurn).unwrap();
        assert_eq!(cost(&g), 6, "the base cost 4 comes back and the +2 stays");
    }
}

mod chosen {
    use crate::common::*;
    use cardsim_core::effect::Target;
    use cardsim_core::{
        Ability, Action, CardDef, CardId, CardKind, ChoiceFilter, Effect, Keywords, Phase, Pick,
        Seat, Trigger, Value,
    };

    /// 選んだカードのコストをXにする形は、手札でのコスト変更を反映する [rule:cost.chosen-card]。
    #[test]
    fn x_is_the_chosen_cards_current_cost() {
        let mut db = db();
        db.insert(CardDef {
            id: CardId::new(300),
            name: "cost spell".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![
                Ability::new(
                    Trigger::Spell,
                    Effect::Seq(vec![
                        Effect::Discard(0),
                        Effect::Damage(Target::EnemyFollowers, Value::DiscardedCost),
                    ]),
                )
                .choose(ChoiceFilter::AllyHandCard, 1),
            ],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(301),
            name: "chosen card".to_string(),
            kind: CardKind::Follower,
            cost: 5,
            atk: 1,
            life: 1,
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(302),
            name: "enemy follower".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 6,
            ..Default::default()
        });
        let mut g = build_game(&db, [deck(1, 30), deck(1, 30)], 1);
        g.phase = Phase::Main(Seat::First);
        g.turn = 1;
        g.players[0].max_pp = 1;
        g.players[0].pp = 1;
        let mut chosen = make_hand_card(901, 301);
        chosen.state_mut().cost = cardsim_core::Timed::settled(-3);
        g.players[0].hand = vec![make_hand_card(900, 300), chosen];
        g.players[1].board = vec![make_unit(
            500,
            302,
            CardKind::Follower,
            1,
            6,
            Keywords::NONE,
            0,
        )];
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        g.step(&db, Action::Choose(Pick::Hand(0))).expect("choose");
        assert_eq!(
            g.players[1].board[0].life, 4,
            "5 - 3 = 2 damage, not the printed 5"
        );
    }
}

mod enhance {
    use crate::common::*;
    use cardsim_core::effect::Target;
    use cardsim_core::{Ability, Action, CardDef, CardId, CardKind, Cond, Effect, Seat, Trigger};

    // 【エンハンス】を選んでプレイしたときは、コスト変更に関係なくエンハンスの値を払う [rule:cost.enhance]。
    #[test]
    fn enhance_pays_the_enhance_cost_not_the_discounted_cost() {
        let mut db = db();
        db.insert(CardDef {
            id: CardId::new(60),
            name: "enhance test".to_string(),
            kind: CardKind::Follower,
            cost: 3,
            atk: 1,
            life: 1,
            enhance: vec![5],
            abilities: vec![Ability::new(
                Trigger::Fanfare,
                Effect::If(
                    Cond::Enhanced(5),
                    Box::new(Effect::Damage(Target::EnemyLeader, 2.into())),
                ),
            )],
            ..Default::default()
        });
        let mut g = build_game(&db, [deck(1, 30), deck(1, 30)], 1);
        let me = player_mut(&mut g, Seat::First);
        me.max_pp = 5;
        me.pp = 5;
        let mut card = make_hand_card(900, 60);
        card.state_mut().cost = cardsim_core::Timed::settled(-2); // 手札でのコストは1だが、【エンハンス】では5を払う。
        me.hand = vec![card];
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(g.player(Seat::First).pp, 0, "paid 5, not the discounted 1");
        assert_eq!(g.player(Seat::Second).life, 18, "enhance worked");
    }
}

/// デッキのコストを指定する効果 [rule:cost.deck-set]。
mod deck_cost_set {
    use crate::cards::builders::*;
    use cardsim_core::{CardDb, CardDef, CardFilter, CardId, Cond, CostChange, Effect, Seat};

    const CHEAP: u32 = 530;
    const SIX: u32 = 531;
    const ELEVEN: u32 = 532;
    const SET_FIVE: u32 = 533;
    const DRAW_ALL: u32 = 534;
    const HALVE: u32 = 535;
    const ADD_THREE: u32 = 536;

    fn costly(id: u32, cost: u8) -> CardDef {
        CardDef {
            cost,
            ..follower(id, 1, 1, Vec::new())
        }
    }

    fn test_db() -> CardDb {
        db_with([
            costly(CHEAP, 4),
            costly(SIX, 6),
            costly(ELEVEN, 11),
            spell(
                SET_FIVE,
                Effect::ModifyDeckCosts {
                    filter: CardFilter {
                        min_cost: Some(6),
                        ..CardFilter::ANY
                    },
                    change: CostChange::Set(5),
                },
            ),
            spell(DRAW_ALL, Effect::Draw(3.into())),
            spell(HALVE, Effect::HalveDeckCosts),
            spell(
                ADD_THREE,
                Effect::ModifyDeckCosts {
                    filter: CardFilter::ANY,
                    change: CostChange::Add(3),
                },
            ),
        ])
    }

    /// 手札のコスト（カードID順）を返す。引いた3枚を含む。
    fn drawn_costs(db: &CardDb, before: &[u32]) -> Vec<(u32, u8)> {
        let mut hand = before.to_vec();
        hand.push(DRAW_ALL);
        let mut g = setup(db, &hand);
        set_deck(&mut g, Seat::First, &[CHEAP, SIX, ELEVEN]);
        for _ in 0..hand.len() {
            play(&mut g, db, 0);
        }
        let mut out: Vec<(u32, u8)> = g
            .player(Seat::First)
            .hand
            .iter()
            .map(|c| {
                let id = c.seen().unwrap().0;
                (id.raw(), c.cost(db.get(id)))
            })
            .collect();
        out.sort_unstable();
        out
    }

    #[test]
    fn only_cards_at_or_above_the_cost_are_set() {
        let db = test_db();
        assert_eq!(
            drawn_costs(&db, &[SET_FIVE]),
            [(CHEAP, 4), (SIX, 5), (ELEVEN, 5)]
        );
    }

    /// 前の半減と±は上書きされ、後の半減と±は指定した値に働く。
    #[test]
    fn a_set_overwrites_earlier_changes_and_later_changes_apply_to_it() {
        let db = test_db();
        // 半減して4→2、6→3、11→6。コスト6以上は11だけ（11→5）。
        assert_eq!(
            drawn_costs(&db, &[HALVE, SET_FIVE]),
            [(CHEAP, 2), (SIX, 3), (ELEVEN, 5)]
        );
        // +3して7、9、14。すべて6以上なので5になり、その後の+3は8。
        assert_eq!(
            drawn_costs(&db, &[ADD_THREE, SET_FIVE, ADD_THREE]),
            [(CHEAP, 8), (SIX, 8), (ELEVEN, 8)]
        );
    }

    #[test]
    fn a_card_in_hand_is_not_touched() {
        let db = test_db();
        let mut g = setup(&db, &[SET_FIVE, ELEVEN]);
        play(&mut g, &db, 0);
        let card = &g.player(Seat::First).hand[0];
        assert_eq!(card.cost(db.get(CardId::new(ELEVEN))), 11);
    }

    /// 「これのコストがn以下なら」はプレイ時のコストがnと等しい場合も満たす [rule:cost.own-cost-at-play]。
    #[test]
    fn the_condition_on_this_cost_counts_up_to_the_bound() {
        const GATE: u32 = 537;
        let mut db = test_db();
        db.insert(spell(
            GATE,
            Effect::If(Cond::ThisCostAtMost(1), Box::new(Effect::Draw(1.into()))),
        ));
        for (cost, hand_after) in [(1, 1), (2, 0)] {
            let mut card = db.get(CardId::new(GATE)).clone();
            card.cost = cost;
            let mut db = db.clone();
            db.insert(card);
            let mut g = setup(&db, &[GATE]);
            play(&mut g, &db, 0);
            assert_eq!(g.player(Seat::First).hand.len(), hand_after, "cost {cost}");
        }
    }
}
