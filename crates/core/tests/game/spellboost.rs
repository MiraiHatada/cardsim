//! 【スペルブースト】 [rule:resolve.queue-order] ほか。

mod ordering {
    use crate::cards::ordering::*;
    use cardsim_core::effect::Target;
    use cardsim_core::{CardId, Effect, Keywords, Seat};

    // ----- スペルブースト -------------------------------------------------------

    /// 効果による【スペルブースト時】は能力の残りを待つ [rule:resolve.queue-order]。
    /// スペルのプレイそのものも手札のカードを1回ブーストするので、トリガーは2回働くことがある。どちらも出す段の後に働く。
    #[test]
    fn spellboost_trigger_waits_for_the_rest_of_the_ability() {
        let db = order_db(Effect::Seq(vec![
            Effect::Spellboost(Target::AllyHandCards, 1.into()),
            Effect::Summon(CardId::new(PLAIN), 1.into()),
        ]));
        let mut g = setup(&db);
        player_mut(&mut g, Seat::First)
            .hand
            .push(make_hand_card(700, BOOSTED));
        cast(&mut g, &db);
        let board = &g.player(Seat::First).board;
        assert_eq!(board.len(), 1);
        assert_eq!(board[0].card, CardId::new(PLAIN));
        assert!(
            board[0].keywords.contains(Keywords::INDESTRUCTIBLE),
            "the spellboost trigger works after the summon, so it can grant indestructible to it"
        );
    }

    /// 処理待ちの【スペルブースト時】は、解決する時点の回数を読む [rule:spellboost.x-at-resolve]。
    /// スペルのプレイで1回、能力で1回ずつ2回ブーストすると、3つの項目はどれも3回後の回数を読み、3回働く。積んだ時点の回数なら、3つ目だけが働く。
    #[test]
    fn a_queued_spellboost_trigger_reads_the_count_at_resolution() {
        let db = order_db(Effect::Seq(vec![
            Effect::Spellboost(Target::AllyHandCards, 1.into()),
            Effect::Spellboost(Target::AllyHandCards, 1.into()),
        ]));
        let mut g = setup(&db);
        player_mut(&mut g, Seat::First)
            .hand
            .push(make_hand_card(700, BOOST_COUNT));
        cast(&mut g, &db);
        assert_eq!(
            g.player(Seat::Second).life,
            11,
            "the three queued triggers all read three boosts and deal 3 each"
        );
    }
}

mod spellboost_cards {
    use crate::cards::spellboost_cards::*;

    use cardsim_core::{Action, CardId, Seat};

    /// 「自分の手札すべて」のような範囲の対象は、デッキのカードには適用されない（デッキを探すのは id で指したときだけ）。
    #[test]
    fn range_targets_do_not_change_deck_cards() {
        let db = spellboost_db();
        let mut g = build_game(&db, [deck(1, 30), deck(1, 30)], 3);
        let me = player_mut(&mut g, Seat::First);
        me.hand = vec![make_hand_card(500, RANGE), make_hand_card(501, 2)];
        me.max_pp = 10;
        me.pp = 10;
        // デッキのカードも個体のIDを持つ。
        let in_deck = deck_card(&mut g, 3);
        player_mut(&mut g, Seat::First).deck = vec![in_deck].into();

        g.step(&db, Action::Play { hand: 0 }).unwrap();

        let hand_card = g
            .player(Seat::First)
            .hand
            .iter()
            .find(|h| h.card == CardId::new(2))
            .expect("the hand card stays");
        assert_eq!(
            hand_card.cost(db.get(hand_card.card)),
            1,
            "2 - 1 in the hand"
        );
        assert_eq!(hand_card.state.atk_mod, 1);

        let deck_card = &g.player(Seat::First).deck[0];
        assert_eq!(deck_card.card, CardId::new(3));
        assert_eq!(
            deck_card.state.cost_mod, 0,
            "the deck card is not a hand card"
        );
        assert_eq!(
            (
                deck_card.state.atk_mod,
                deck_card.state.life_mod,
                deck_card.state.deck_atk_mod,
                deck_card.state.deck_life_mod
            ),
            (0, 0, 0, 0)
        );
    }

    /// 能力の前の段でデッキに戻したカードは、id で指していればデッキでも見つかる（「デッキに戻したカードでもコストが下がる」）。
    #[test]
    fn a_card_returned_to_the_deck_is_found_by_identity() {
        let db = spellboost_db();
        let mut g = build_game(&db, [deck(1, 30), deck(1, 30)], 3);
        let me = player_mut(&mut g, Seat::First);
        me.hand = vec![
            make_hand_card(600, TO_DECK_AND_CHEAPEN),
            make_hand_card(601, 2),
        ];
        me.deck.clear();
        me.max_pp = 10;
        me.pp = 10;

        g.step(&db, Action::Play { hand: 0 }).unwrap();
        g.step(&db, Action::Choose(cardsim_core::Pick::Hand(0)))
            .unwrap();

        let deck = &g.player(Seat::First).deck;
        assert_eq!(deck.len(), 1);
        assert_eq!(deck[0].card, CardId::new(2));
        assert_eq!(deck[0].id, test_id(601), "the identity stays in the deck");
        assert_eq!(deck[0].state.cost_mod, -1, "cheapened while in the deck");
    }
}
