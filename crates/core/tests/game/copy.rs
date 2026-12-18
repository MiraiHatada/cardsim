//! コピー [rule:copy.inherits] ほか。

mod zone_moves {
    use crate::cards::zone_moves::*;

    use cardsim_core::state::MAX_HAND;
    use cardsim_core::{
        Ability, Action, CardDef, CardId, CardKind, Effect, Held, Keywords, Seat, Trigger,
        ViewEvent,
    };

    /// コピーに与えられたテキストとして写す能力を持つカード。
    const GIVEN_TEXT: u32 = 330;

    #[test]
    fn copies_of_enemy_cards_leave_the_originals_alone() {
        let db = stat_up_and_copy_db();
        let mut g = setup(&db, &[326]);
        let mut h = make_hand_card(800, 11);
        h.state.cost_mod = -2;
        player_mut(&mut g, Seat::Second).hand = vec![h];
        play(&mut g, &db, 0);
        assert_eq!(g.player(Seat::Second).hand.len(), 1);
        let copy = &g.player(Seat::First).hand[0];
        assert_eq!(
            (copy.card, copy.state.cost_mod),
            (CardId::new(11), -2),
            "a copy keeps its changes"
        );

        let mut g = setup(&db, &[327]);
        let deck = g.player(Seat::Second).deck.clone();
        play(&mut g, &db, 0);
        assert_eq!(g.player(Seat::Second).deck, deck);
        assert_eq!(g.player(Seat::First).hand.len(), 5);
    }

    #[test]
    fn a_deck_copy_keeps_the_changes_and_the_deck_card_itself() {
        let mut db = stat_up_and_copy_db();
        db.insert(CardDef {
            id: CardId::new(GIVEN_TEXT),
            name: format!("given text {GIVEN_TEXT}"),
            kind: CardKind::Follower,
            cost: 1,
            abilities: vec![Ability::granted(
                Trigger::last_words(),
                Effect::Draw(1.into()),
            )],
            ..Default::default()
        });
        let mut g = setup(&db, &[327]);
        let mut card = deck_card(&mut g, 11);
        let deck_id = card.id;
        // 手札から戻したカードの変化・デッキで受けた変化・デッキ全体のコストの変化を重ねる。
        card.state.atk_mod = 2;
        card.state.life_mod = 1;
        card.state.deck_atk_mod = 1;
        card.state.deck_life_mod = 2;
        card.state.cost_mod = -1;
        card.state.deck_halvings = 1;
        card.state.deck_cost_add = -1;
        card.state.spellboosts = 2;
        card.state.evolutions_seen = 3;
        card.state.keywords = Keywords::RUSH;
        card.state.held = Held::ALL.without(Held::of_last_words(&db, CardId::new(308)));
        card.state.granted = Some(Box::new(vec![(CardId::new(GIVEN_TEXT), 0)]));
        player_mut(&mut g, Seat::Second).deck = vec![card.clone()].into();

        play(&mut g, &db, 0);

        assert_eq!(
            g.player(Seat::Second).deck.cards().to_vec(),
            vec![card.clone()],
            "the deck keeps its card and the card keeps its changes"
        );
        assert_eq!(
            g.player(Seat::First).cards_created,
            1,
            "the copy counts as a created card"
        );
        let copy = &g.player(Seat::First).hand[0];
        assert_eq!(copy.card, CardId::new(11));
        assert_ne!(copy.id, deck_id, "the copy gets a new identity");
        assert_eq!(
            (
                copy.state.atk_mod,
                copy.state.life_mod,
                copy.state.deck_atk_mod,
                copy.state.deck_life_mod
            ),
            (2, 1, 1, 2),
            "the stats and the deck buffs are kept"
        );
        assert_eq!(
            (copy.state.spellboosts, copy.state.evolutions_seen),
            (2, 3),
            "the spellboost count and the gauge are kept"
        );
        assert_eq!(copy.state.keywords, Keywords::RUSH);
        assert_eq!(
            copy.state.held, card.state.held,
            "the lost abilities are kept"
        );
        assert_eq!(copy.granted(), &[(CardId::new(GIVEN_TEXT), 0)]);
        assert_eq!(
            copy.cost(db.get(copy.card)),
            1,
            "the deck cost (4 - 1, halved, - 1) becomes the cost in hand"
        );
        assert_eq!(
            (copy.state.deck_halvings, copy.state.deck_cost_add),
            (0, 0),
            "the copy is not in the deck any more"
        );
    }

    #[test]
    fn a_deck_copy_picks_cards_by_identity_not_by_name() {
        let db = stat_up_and_copy_db();
        let mut g = setup(&db, &[327]);
        let mut first = deck_card(&mut g, 11);
        first.state.atk_mod = 1;
        let mut second = deck_card(&mut g, 11);
        second.state.atk_mod = 2;
        player_mut(&mut g, Seat::Second).deck = vec![first, second].into();

        play(&mut g, &db, 0);

        let hand = &g.player(Seat::First).hand;
        assert_eq!(
            hand.iter().map(|h| h.card).collect::<Vec<_>>(),
            vec![CardId::new(11), CardId::new(11)],
            "both copies of the same name are made"
        );
        assert_ne!(hand[0].id, hand[1].id, "each copy has its own identity");
        let mut mods = hand.iter().map(|h| h.state.atk_mod).collect::<Vec<_>>();
        mods.sort_unstable();
        assert_eq!(mods, vec![1, 2], "the two different cards were copied");
        assert_eq!(g.player(Seat::First).cards_created, 2);
        assert_eq!(g.player(Seat::Second).deck.len(), 2);
    }

    #[test]
    fn a_deck_copy_that_does_not_fit_burns_and_is_counted() {
        let db = stat_up_and_copy_db();
        let mut g = setup(&db, &[327]);
        let first = deck_card(&mut g, 10);
        let second = deck_card(&mut g, 11);
        let deck_ids = [first.id, second.id];
        player_mut(&mut g, Seat::Second).deck = vec![first, second].into();
        let deck = g.player(Seat::Second).deck.cards().to_vec();
        let me = player_mut(&mut g, Seat::First);
        while me.hand.len() < MAX_HAND {
            me.hand.push(make_hand_card(700 + me.hand.len() as u32, 1));
        }

        // プレイで1枠空くので、2枚のコピーのうち1枚だけが入り、もう1枚はあふれる。
        let moments = g
            .step_recording(&db, Action::Play { hand: 0 })
            .expect("play");
        let burned = moments
            .iter()
            .find_map(|moment| match moment.event {
                ViewEvent::Burned {
                    seat: Seat::First,
                    card,
                } => Some(card.truth),
                _ => None,
            })
            .expect("the other copy burns");

        let me = g.player(Seat::First);
        assert_eq!(
            me.hand.len(),
            MAX_HAND,
            "the free slot is filled by one copy"
        );
        let copies: Vec<_> = me
            .hand
            .iter()
            .filter(|h| h.card == CardId::new(10) || h.card == CardId::new(11))
            .collect();
        assert_eq!(copies.len(), 1, "one copy fits");
        let copy = copies[0];
        assert!(!deck_ids.contains(&copy.id), "the copy has a new identity");
        assert!(me.banished.is_empty(), "the other copy is not banished");
        assert_ne!(burned, copy.card, "the burned copy is a different kind");
        assert!(
            burned == CardId::new(10) || burned == CardId::new(11),
            "the burned copy is one of the deck cards"
        );
        assert_eq!(
            me.cards_sent_to_cemetery, 2,
            "the spell and the overflowed copy"
        );
        assert_eq!(me.cards_created, 2, "both copies are counted");
        assert_eq!(
            g.player(Seat::Second).deck.cards().to_vec(),
            deck,
            "the deck keeps its cards and their changes"
        );
    }
}

mod effect_steps {
    use crate::cards::effect_steps::*;

    use cardsim_core::{Action, Seat};

    // ----- このカードのコピーを場に出す ---------------------------------

    #[test]
    fn the_copy_keeps_the_current_stats_and_chains_to_the_board_limit() {
        // 《FAQ:bf7m_i6su》：4/6の(card:10313110)のコピーは4/5、そのコピーは4/4…と場の上限まで続く。
        let db = effect_steps_db();
        let mut g = start(&db, &[UNITY, 1, 2, 3]);
        g.step(&db, Action::Play { hand: 0 }).expect("play unity");
        let me = g.player(Seat::First);
        let stats: Vec<(i32, i32)> = me.board.iter().map(|u| (u.atk, u.life)).collect();
        assert_eq!(
            stats,
            vec![(4, 6), (4, 5), (4, 4), (4, 3), (4, 2)],
            "-0/-1 stacks up to the board limit (5)"
        );
        assert_eq!(
            me.cards_created, 5,
            "5 copies made (the last one, banished at the board limit, counts too)"
        );
    }

    #[test]
    fn a_full_board_stops_the_chain_at_once() {
        let db = effect_steps_db();
        let mut g = start(&db, &[UNITY, 1, 2, 3]);
        for i in 0..3u32 {
            my_unit(&mut g, 50 + i, 2, 2, 2);
        }
        g.step(&db, Action::Play { hand: 0 }).expect("play unity");
        let me = g.player(Seat::First);
        assert_eq!(me.board.len(), 5, "3 + the card + 1 copy");
        assert_eq!(
            (me.board[3].atk, me.board[3].life),
            (4, 6),
            "the card itself is unchanged"
        );
        assert_eq!(
            (me.board[4].atk, me.board[4].life),
            (4, 5),
            "the copy is -0/-1"
        );
        assert_eq!(
            me.cards_created, 2,
            "the second copy is banished at the board limit"
        );
    }
}
