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

    use cardsim_core::{CardFilter, CardId, CardKind, Class, Effect, Seat};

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
        let drawn: Vec<_> = me.hand.iter().map(|h| h.card).collect();
        assert_eq!(drawn, vec![CardId::new(DRAGON_SPELL)]);
        let mut remaining: Vec<CardId> = me.deck.iter().map(|h| h.card).collect();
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
            let drawn = g.player(Seat::First).hand[0].card;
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
