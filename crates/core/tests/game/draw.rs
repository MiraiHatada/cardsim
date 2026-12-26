//! 引く [rule:resolve.queue-order] ほか。

mod ordering {
    use crate::cards::ordering::*;
    use cardsim_core::effect::Target;
    use cardsim_core::{Effect, Rewrite, Seat};

    // ----- 引いたとき -----------------------------------------------------------

    /// 「これを引いたとき」は、カードを引いた能力全体を待つ [rule:resolve.queue-order]。
    #[test]
    fn drawn_trigger_waits_for_the_rest_of_the_ability() {
        let db = order_db(Effect::Seq(vec![
            Effect::Draw(1.into()),
            Effect::Grant(
                Target::EnemyFollowers,
                Rewrite::IndestructibleByAbilities.into(),
            ),
        ]));
        let mut g = setup(&db);
        set_deck(&mut g, Seat::First, &[DRAWN_DESTROYER]);
        enemy(&mut g, &[2]);
        cast(&mut g, &db);
        assert_eq!(
            g.player(Seat::Second).board.len(),
            1,
            "indestructible was granted before the drawn card's trigger worked"
        );
    }
}

mod primitives {
    use crate::cards::primitives::*;

    use cardsim_core::{CardFilter, CardId, CardKind, Class, Effect, ReserveCard, Seat};

    // 条件付きドローは合うカードが無ければ何も起きず、デッキ切れにもならない [rule:draw.conditional-none]。
    #[test]
    fn filtered_draw_takes_only_matching_cards_and_never_decks_out() {
        let filter = CardFilter {
            kind: Some(CardKind::Spell),
            class: Some(Class::Dragon),
            min_cost: Some(2),
            max_cost: Some(2),
            ..CardFilter::ANY
        };
        let db = spell_db(Effect::DrawFiltered(filter, 2), None);
        let mut g = setup(&db, 0);
        set_deck(&mut g, Seat::First, &[1, DRAGON_SPELL, 8, 1, SPELL]);
        cast(&mut g, &db);
        let me = g.player(Seat::First);
        let drawn: Vec<_> = me.hand.iter().map(ReserveCard::card).collect();
        assert_eq!(drawn, vec![CardId::new(DRAGON_SPELL)]);
        let mut remaining: Vec<CardId> = me.deck.iter().map(ReserveCard::card).collect();
        remaining.sort_unstable();
        assert_eq!(
            remaining,
            vec![
                CardId::new(1),
                CardId::new(1),
                CardId::new(8),
                CardId::new(SPELL),
            ],
            "only the matching card is taken"
        );
        assert!(!g.is_over());
    }

    // 条件に適合するカードの中からも一様に選ぶ [fact:deck.draw-random] [rule:random.equal-chance]。
    // 条件に適合する2種類を3枚と1枚置き、多数の seed で数えた割合を手で数えた値と比べる。
    #[test]
    fn a_filtered_draw_is_uniform_among_the_matching_cards() {
        const GAMES: usize = 800;
        let filter = CardFilter {
            max_cost: Some(2),
            ..CardFilter::ANY
        };
        let db = spell_db(Effect::DrawFiltered(filter, 1), None);
        let mut same: u32 = 0;
        for seed in 0..GAMES as u64 {
            let mut g = setup(&db, seed);
            set_deck(&mut g, Seat::First, &[1, 2, 2, 2]);
            cast(&mut g, &db);
            let drawn = g.player(Seat::First).hand[0].card();
            if drawn == CardId::new(2) {
                same += 1;
            }
        }
        let ratio = f64::from(same) / GAMES as f64;
        assert!(
            (0.70..=0.80).contains(&ratio),
            "the same card was drawn {same} of {GAMES} times"
        );
    }
}

mod deck_cards {
    use crate::cards::deck_cards::*;

    use cardsim_core::{Action, CardId, Seat};

    // ----- CardFilter の体力 -------------------------------------------

    #[test]
    fn the_crest_draws_only_a_follower_with_life_four() {
        // (card:10363112): 体力4のフォロワーをデッキから1枚引く。
        let db = deck_cards_db();
        let mut g = start(&db, &[1, 2, 3, 4], &[FOLLOWER_3, FOLLOWER_4, FOLLOWER_5]);
        let crest = cardsim_core::Crest {
            id: test_id(900),
            card: CardId::new(CREST_ALLY),
            countdown: Some(4),
            once_used: false,
            options_used: 0,
            seq_step: 0,
        };
        player_mut(&mut g, Seat::First)
            .leader_area
            .crests
            .push(crest);
        end_turns(&mut g, &db, 1);
        assert_eq!(
            hand_cards(&g, Seat::First).last().copied(),
            Some(FOLLOWER_4),
            "draws only the life-4 follower (life 3 and 5 stay)"
        );
        assert_eq!(deck_costs(&g, &db), vec![3, 5]);
        // 体力4のフォロワーがデッキに無ければ何も起きない（デッキ切れで負けることもない）。
        let mut g = start(&db, &[1, 2, 3, 4], &[FOLLOWER_3, FOLLOWER_5]);
        let crest = cardsim_core::Crest {
            id: test_id(900),
            card: CardId::new(CREST_ALLY),
            countdown: Some(4),
            once_used: false,
            options_used: 0,
            seq_step: 0,
        };
        player_mut(&mut g, Seat::First)
            .leader_area
            .crests
            .push(crest);
        let hand_before = g.player(Seat::First).hand.len();
        end_turns(&mut g, &db, 1);
        assert_eq!(
            g.player(Seat::First).hand.len(),
            hand_before,
            "nothing happens without a matching card"
        );
        assert!(!g.is_over());
    }

    // ----- CardFilter のコストを Value から ----------------------------

    #[test]
    fn the_grasshopper_draws_a_follower_whose_cost_is_the_combo_count() {
        // (card:10111140): コストXのフォロワーをデッキから1枚引く。Xの値は自分の【コンボ】。
        // スペルを1枚プレイしてコンボ2になったところでプレイすると、自身も数えてX = 3になる。
        let db = deck_cards_db();
        let mut g = start(
            &db,
            &[SPELL_SIX, GRASSHOPPER],
            &[FOLLOWER_1, FOLLOWER_2, FOLLOWER_3],
        );
        player_mut(&mut g, Seat::First).combo = 1;
        g.step(&db, Action::Play { hand: 0 }).expect("play a spell");
        g.step(&db, Action::Play { hand: 0 })
            .expect("play grasshopper");
        assert_eq!(g.player(Seat::First).combo, 3);
        assert_eq!(
            hand_cards(&g, Seat::First),
            vec![FOLLOWER_3],
            "the combo counts 3, so the cost-3 follower comes"
        );
        assert_eq!(
            g.player(Seat::First).deck.len(),
            2,
            "draws just one from the deck"
        );
    }
}

mod drawn_subject {
    use crate::common::*;
    use cardsim_core::effect::{Event, Target};
    use cardsim_core::{
        Ability, Action, CardDef, CardId, CardKind, Cond, Effect, Seat, Trigger, Watch, Zone,
    };

    const DRAWN: u32 = 901;
    const DRAW_SPELL: u32 = 902;

    /// 効果で引いたカードの「これを引いたとき」に `Ctx::subject` が渡ることを確かめる [rule:draw.when-drawn-draws]。
    /// `Ctx::subject` の有無で判定する `Cond::AttackingFollower` を利用する。
    #[test]
    fn a_drawn_trigger_receives_the_drawn_card_as_its_subject() {
        let mut db = db();
        db.insert(CardDef {
            id: CardId::new(DRAWN),
            name: "drawn subject follower".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities: vec![Ability::new(
                Watch::on(Event::Drawn).at(Zone::HAND),
                Effect::If(
                    Cond::AttackingFollower,
                    Box::new(Effect::Buff(Target::This, 1, 0)),
                ),
            )],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(DRAW_SPELL),
            name: "draw one".to_string(),
            kind: CardKind::Spell,
            cost: 0,
            abilities: vec![Ability::new(Trigger::Spell, Effect::Draw(1.into()))],
            ..Default::default()
        });
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        player_mut(&mut game, Seat::First).hand = vec![make_hand_card(500, DRAW_SPELL)];
        player_mut(&mut game, Seat::First).max_pp = 10;
        player_mut(&mut game, Seat::First).pp = 10;
        set_deck(&mut game, Seat::First, &[DRAWN]);
        game.step(&db, Action::Play { hand: 0 })
            .expect("play draw spell");
        let drawn = game
            .player(Seat::First)
            .hand
            .iter()
            .find(|h| h.card() == CardId::new(DRAWN))
            .expect("the follower is drawn");
        assert_eq!(
            drawn.state().atk_mod,
            1,
            "the drawn trigger receives the drawn card as its subject"
        );
    }
}

/// デッキで今のコストが最大のカードを引く [rule:deck.draw-highest-cost]。
mod draw_highest_cost {
    use crate::cards::builders::*;
    use cardsim_core::effect::Target;
    use cardsim_core::{
        Action, CardDb, CardDef, CardFilter, CardKind, CostChange, Effect, Game, Seat,
    };

    const SMALL: u32 = 540;
    const BIG_A: u32 = 541;
    const BIG_B: u32 = 542;
    const DRAW: u32 = 543;
    const CUT: u32 = 544;
    const DRAW_FREE: u32 = 545;

    fn costly(id: u32, cost: u8) -> CardDef {
        CardDef {
            cost,
            ..follower(id, 1, 1, Vec::new())
        }
    }

    fn test_db() -> CardDb {
        db_with([
            costly(SMALL, 2),
            costly(BIG_A, 8),
            costly(BIG_B, 8),
            spell(
                DRAW,
                Effect::DrawHighestCost(CardFilter {
                    kind: Some(CardKind::Follower),
                    ..CardFilter::ANY
                }),
            ),
            spell(
                CUT,
                Effect::ModifyDeckCosts {
                    filter: CardFilter {
                        min_cost: Some(8),
                        ..CardFilter::ANY
                    },
                    change: CostChange::Set(1),
                },
            ),
            spell(
                DRAW_FREE,
                Effect::Seq(vec![
                    Effect::DrawHighestCost(CardFilter::ANY),
                    Effect::SetCostUntilEndOfTurn(Target::Added, 0),
                ]),
            ),
        ])
    }

    fn drawn(db: &CardDb, hand: &[u32], deck: &[u32], seed: u64) -> Vec<u32> {
        let mut g = setup_seeded(db, hand, seed);
        set_deck(&mut g, Seat::First, deck);
        for _ in 0..hand.len() {
            play(&mut g, db, 0);
        }
        g.player(Seat::First)
            .hand
            .iter()
            .map(|c| c.seen().unwrap().0.raw())
            .collect()
    }

    #[test]
    fn a_random_one_of_the_highest_cost_is_drawn() {
        let db = test_db();
        let mut seen = std::collections::BTreeSet::new();
        for seed in 0..40 {
            let hand = drawn(&db, &[DRAW], &[SMALL, BIG_A, BIG_B, SMALL], seed);
            assert!(hand == [BIG_A] || hand == [BIG_B], "{hand:?}");
            seen.insert(hand[0]);
        }
        assert_eq!(seen.len(), 2, "both ties can be drawn");
    }

    #[test]
    fn the_current_cost_in_the_deck_is_compared() {
        let db = test_db();
        assert_eq!(drawn(&db, &[CUT, DRAW], &[BIG_A, SMALL], 1), [SMALL]);
    }

    #[test]
    fn nothing_happens_without_a_matching_card() {
        let db = test_db();
        // デッキはスペルだけ。デッキ切れの敗北にもならない。
        let mut g = setup(&db, &[DRAW]);
        set_deck(&mut g, Seat::First, &[8, 8]);
        play(&mut g, &db, 0);
        assert!(g.player(Seat::First).hand.is_empty());
        assert_eq!(g.player(Seat::First).deck.len(), 2);
        g.step(&db, Action::EndTurn).expect("the game goes on");
    }

    #[test]
    fn a_later_step_can_change_the_cost_of_the_drawn_card_for_the_turn() {
        let db = test_db();
        let mut g = setup(&db, &[DRAW_FREE]);
        set_deck(&mut g, Seat::First, &[SMALL, BIG_A]);
        play(&mut g, &db, 0);
        let cost = |g: &Game| {
            let card = &g.player(Seat::First).hand[0];
            card.cost(db.get(card.card()))
        };
        assert_eq!(cost(&g), 0);
        g.step(&db, Action::EndTurn).expect("end turn");
        assert_eq!(cost(&g), 8, "the change ends with the turn");
    }
}
