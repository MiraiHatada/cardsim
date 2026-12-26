//! コピー [rule:copy.inherits] ほか。

mod zone_moves {
    use crate::cards::zone_moves::*;

    use cardsim_core::state::MAX_HAND;
    use cardsim_core::{
        Ability, Action, CardDb, CardDef, CardId, CardKind, ChoiceFilter, Effect, Held, Keywords,
        Pick, ReserveCard, Seat, Trigger, ViewEvent, Watch,
    };

    /// コピーに与えられたテキストとして写す能力を持つカード。
    const GIVEN_TEXT: u32 = 330;

    /// 相手のデッキのカードをコピーしても相手のデッキは減らず、コピーは自分のターンに自分のPPを払ってプレイできる [rule:copy.enemy-deck-no-decrease] [rule:copy.enemy-deck-random]。
    #[test]
    fn copies_of_enemy_cards_leave_the_originals_alone() {
        let db = stat_up_and_copy_db();
        let mut g = setup(&db, &[326]);
        let mut h = make_hand_card(800, 11);
        h.state_mut().cost = cardsim_core::Timed::settled(-2);
        player_mut(&mut g, Seat::Second).hand = vec![h];
        play(&mut g, &db, 0);
        assert_eq!(g.player(Seat::Second).hand.len(), 1);
        let copy = &g.player(Seat::First).hand[0];
        assert_eq!(
            (copy.card(), copy.state().cost.permanent()),
            (CardId::new(11), -2),
            "a copy keeps its changes"
        );

        let mut g = setup(&db, &[327]);
        let deck = g.player(Seat::Second).deck.clone();
        play(&mut g, &db, 0);
        assert_eq!(g.player(Seat::Second).deck, deck);
        assert_eq!(g.player(Seat::First).hand.len(), 5);

        // コピーしたカードは自分のターンに自分のPPを払ってプレイできる。
        let copied = g.player(Seat::First).hand[0].card();
        let pp = g.player(Seat::First).pp;
        play(&mut g, &db, 0);
        let me = g.player(Seat::First);
        assert_eq!(me.pp, pp - 1, "paid its own cost");
        assert_eq!(me.board.len(), 1);
        assert_eq!(me.board[0].card, copied);
    }

    /// コピーは相手のデッキにある元のカードの変化と、その時点のコストを引き継ぐ [rule:copy.enemy-deck-inherits]。
    /// 手札には別の個体として加わる [rule:copy.enemy-deck-random]。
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
        card.state_mut().atk_mod = 2;
        card.state_mut().life_mod = 1;
        card.state_mut().deck_atk_mod = 1;
        card.state_mut().deck_life_mod = 2;
        card.state_mut().cost = cardsim_core::Timed::settled(-2);
        card.state_mut().deck_halvings = 1;
        card.state_mut().deck_cost_add = -1;
        card.state_mut().spellboosts = 2;
        card.state_mut().evolutions_seen = 3;
        card.state_mut().keywords = Keywords::RUSH;
        card.state_mut().held = Held::ALL.without(Held::of_last_words(&db, CardId::new(308)));
        card.state_mut().granted = Some(Box::new(vec![(CardId::new(GIVEN_TEXT), 0)]));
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
        assert_eq!(copy.card(), CardId::new(11));
        assert_ne!(copy.id, deck_id, "the copy gets a new identity");
        assert_eq!(
            (
                copy.state().atk_mod,
                copy.state().life_mod,
                copy.state().deck_atk_mod,
                copy.state().deck_life_mod
            ),
            (2, 1, 1, 2),
            "the stats and the deck buffs are kept"
        );
        assert_eq!(
            (copy.state().spellboosts, copy.state().evolutions_seen),
            (2, 3),
            "the spellboost count and the gauge are kept"
        );
        assert_eq!(copy.state().keywords, Keywords::RUSH);
        assert_eq!(
            copy.state().held,
            card.state().held,
            "the lost abilities are kept"
        );
        assert_eq!(copy.granted(), &[(CardId::new(GIVEN_TEXT), 0)]);
        assert_eq!(
            copy.cost(db.get(copy.card())),
            0,
            "the deck cost (4 - 2, halved, - 1) becomes the cost in hand"
        );
        assert_eq!(
            (copy.state().deck_halvings, copy.state().deck_cost_add),
            (0, 0),
            "the copy is not in the deck any more"
        );
    }

    /// 選んだカードを除いて1枚ずつ選び、同じカードの別の実体も選べる [rule:copy.enemy-deck-random]。
    #[test]
    fn a_deck_copy_picks_cards_by_identity_not_by_name() {
        let db = stat_up_and_copy_db();
        let mut g = setup(&db, &[327]);
        let mut first = deck_card(&mut g, 11);
        first.state_mut().atk_mod = 1;
        let mut second = deck_card(&mut g, 11);
        second.state_mut().atk_mod = 2;
        player_mut(&mut g, Seat::Second).deck = vec![first, second].into();

        play(&mut g, &db, 0);

        let hand = &g.player(Seat::First).hand;
        assert_eq!(
            hand.iter().map(ReserveCard::card).collect::<Vec<_>>(),
            vec![CardId::new(11), CardId::new(11)],
            "both copies of the same card are made"
        );
        assert_ne!(hand[0].id, hand[1].id, "each copy has its own identity");
        let mut mods = hand.iter().map(|h| h.state().atk_mod).collect::<Vec<_>>();
        mods.sort_unstable();
        assert_eq!(mods, vec![1, 2], "the two different cards were copied");
        assert_eq!(g.player(Seat::First).cards_created, 2);
        assert_eq!(g.player(Seat::Second).deck.len(), 2);
    }

    /// 候補8枚から5枚をコピーすると、選ばれる組は乱数の種によって変わり、どの候補も選ばれうる [rule:copy.enemy-deck-random]。
    #[test]
    fn a_deck_copy_draws_different_sets_and_can_pick_every_candidate() {
        let db = stat_up_and_copy_db();
        let mut chosen: Vec<Vec<u32>> = Vec::new();
        for seed in 0..32 {
            let mut g = build_game(&db, [deck(1, 30), deck(1, 30)], seed);
            let me = player_mut(&mut g, Seat::First);
            me.hand = vec![make_hand_card(900, 327)];
            me.max_pp = 10;
            me.pp = 10;
            let cards: Vec<_> = (1..=8).map(|card| deck_card(&mut g, card)).collect();
            player_mut(&mut g, Seat::Second).deck = cards.into();
            play(&mut g, &db, 0);
            let mut copied: Vec<u32> = g
                .player(Seat::First)
                .hand
                .iter()
                .map(|h| h.card().raw())
                .collect();
            copied.sort_unstable();
            assert_eq!(copied.len(), 5, "five cards are copied");
            assert!(
                copied.windows(2).all(|w| w[0] < w[1]),
                "the five copied cards are distinct: {copied:?}"
            );
            if !chosen.contains(&copied) {
                chosen.push(copied);
            }
        }
        assert!(
            chosen.len() > 1,
            "the chosen set changes with the seed: {chosen:?}"
        );
        let mut seen: Vec<u32> = chosen.iter().flatten().copied().collect();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(
            seen,
            vec![1, 2, 3, 4, 5, 6, 7, 8],
            "every candidate can be chosen"
        );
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
                    ..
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
            .filter(|h| h.card() == CardId::new(10) || h.card() == CardId::new(11))
            .collect();
        assert_eq!(copies.len(), 1, "one copy fits");
        let copy = copies[0];
        assert!(!deck_ids.contains(&copy.id), "the copy has a new identity");
        assert!(me.banished.is_empty(), "the other copy is not banished");
        assert_ne!(burned, copy.card(), "the burned copy is a different kind");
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

    const COPY_TWO_HAND: u32 = 350;

    fn copy_two_hand_db() -> CardDb {
        let mut db = stat_up_and_copy_db();
        db.insert(CardDef {
            id: CardId::new(COPY_TWO_HAND),
            name: "copy two enemy hand cards".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![Ability::new(Trigger::Spell, Effect::CopyEnemyHand(2))],
            ..Default::default()
        });
        db
    }

    /// 相手の手札からランダムにコピーするときは、重複なしで選び、枚数が足りなければある分だけコピーする [rule:copy.enemy-hand-random]。
    #[test]
    fn an_enemy_hand_copy_picks_distinct_cards_and_stops_at_what_exists() {
        let db = copy_two_hand_db();

        // 名前の異なるカード3枚から2枚を選ぶ。シードを変えると選ばれる組も変わる。
        let mut chosen: Vec<Vec<u32>> = Vec::new();
        for seed in 0..32 {
            let mut g = build_game(&db, [deck(1, 30), deck(1, 30)], seed);
            let me = player_mut(&mut g, Seat::First);
            me.hand = vec![make_hand_card(900, COPY_TWO_HAND)];
            me.max_pp = 10;
            me.pp = 10;
            player_mut(&mut g, Seat::Second).hand = vec![
                make_hand_card(800, 1),
                make_hand_card(801, 2),
                make_hand_card(802, 3),
            ];
            play(&mut g, &db, 0);
            assert_eq!(g.player(Seat::Second).hand.len(), 3);
            let mut cards: Vec<u32> = g
                .player(Seat::First)
                .hand
                .iter()
                .map(|h| h.card().raw())
                .collect();
            cards.sort_unstable();
            assert_eq!(cards.len(), 2, "two cards are copied");
            assert_ne!(cards[0], cards[1], "the same card is not copied twice");
            if !chosen.contains(&cards) {
                chosen.push(cards);
            }
        }
        assert!(
            chosen.len() > 1,
            "the copied cards change with the draw: {chosen:?}"
        );
        let mut seen: Vec<u32> = chosen.iter().flatten().copied().collect();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen, vec![1, 2, 3], "every kind of the hand can be drawn");

        // 同じ名前の別の個体を2枚選べる。同じ個体を2回は選ばない。
        let mut g = setup(&db, &[COPY_TWO_HAND]);
        let enemy_hand: Vec<_> = (0..3)
            .map(|i| {
                let mut h = make_hand_card(800 + i, 11);
                h.state_mut().atk_mod = i as i32 + 1;
                h
            })
            .collect();
        player_mut(&mut g, Seat::Second).hand = enemy_hand;
        play(&mut g, &db, 0);
        let hand = &g.player(Seat::First).hand;
        assert_eq!(hand.len(), 2, "two distinct copies");
        let mut mods: Vec<i32> = hand.iter().map(|h| h.state().atk_mod).collect();
        mods.sort_unstable();
        assert_eq!(mods.len(), 2);
        assert_ne!(mods[0], mods[1], "the same card is not copied twice");
        assert_eq!(g.player(Seat::Second).hand.len(), 3);

        // 相手の手札が1枚ならコピーも1枚。
        let mut g = setup(&db, &[COPY_TWO_HAND]);
        player_mut(&mut g, Seat::Second).hand = vec![make_hand_card(800, 11)];
        play(&mut g, &db, 0);
        assert_eq!(g.player(Seat::First).hand.len(), 1);
        assert_eq!(g.player(Seat::Second).hand.len(), 1);
    }

    /// 手札の上限を超えたコピーは燃え、墓場が増える [rule:copy.enemy-hand-random]。
    #[test]
    fn an_enemy_hand_copy_that_does_not_fit_burns_and_is_counted() {
        let db = copy_two_hand_db();
        let mut g = setup(&db, &[COPY_TWO_HAND]);
        player_mut(&mut g, Seat::Second).hand =
            vec![make_hand_card(800, 11), make_hand_card(801, 11)];
        let me = player_mut(&mut g, Seat::First);
        while me.hand.len() < MAX_HAND {
            me.hand.push(make_hand_card(700 + me.hand.len() as u32, 1));
        }
        play(&mut g, &db, 0);
        let me = g.player(Seat::First);
        assert_eq!(me.hand.len(), MAX_HAND, "one copy fills the free slot");
        assert_eq!(me.cemetery, 2, "the spell and the overflowed copy");
        assert_eq!(me.cards_created, 2, "both copies are counted");
        assert_eq!(g.player(Seat::Second).hand.len(), 2);
    }

    const COPY_HAND_TO_BOARD: u32 = 360;
    const COPY_FROM_HAND: u32 = 361;

    fn hand_copy_db() -> CardDb {
        let mut db = stat_up_and_copy_db();
        db.insert(CardDef {
            id: CardId::new(COPY_HAND_TO_BOARD),
            name: "copy a chosen hand follower to the board".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![
                Ability::new(Trigger::Spell, Effect::CopyChosenToBoard(0))
                    .choose(ChoiceFilter::AllyHandFollower, 1),
            ],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(COPY_FROM_HAND),
            name: "copy target with fanfare and enter trigger".to_string(),
            kind: CardKind::Follower,
            cost: 3,
            atk: 2,
            life: 2,
            abilities: vec![
                Ability::new(
                    Trigger::Fanfare,
                    Effect::Damage(cardsim_core::effect::Target::EnemyLeader, 5.into()),
                ),
                Ability::new(
                    Watch::on(cardsim_core::effect::Event::Entered),
                    Effect::Damage(cardsim_core::effect::Target::EnemyLeader, 1.into()),
                ),
            ],
            ..Default::default()
        });
        db
    }

    /// 手札のカードのコピーを場に出すときは、手札での変更を引き継ぎ、プレイではないので【ファンファーレ】は働かず「これが場に出たとき」は働く [rule:copy.inherits] [rule:enter.fanfare-play-only]。
    #[test]
    fn a_copy_from_hand_keeps_the_hand_changes_and_works_enter_triggers() {
        let db = hand_copy_db();
        let mut g = setup(&db, &[COPY_HAND_TO_BOARD, COPY_FROM_HAND]);
        {
            let h = &mut player_mut(&mut g, Seat::First).hand[1];
            h.state_mut().atk_mod = 2;
            h.state_mut().life_mod = 1;
            h.state_mut().keywords = Keywords::RUSH;
            h.state_mut().fused = vec![CardId::new(1), CardId::new(2)];
        }
        play(&mut g, &db, 0);
        g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
        let me = g.player(Seat::First);
        let copy = me.board.first().expect("the copy enters");
        assert_eq!(copy.card, CardId::new(COPY_FROM_HAND));
        assert_eq!((copy.atk, copy.life), (4, 3), "2/2 +2/+1");
        assert!(copy.keywords.contains(Keywords::RUSH), "the hand keyword");
        assert_eq!(copy.fused_kinds, 2, "the fusion kinds are kept");
        assert!(
            me.hand
                .iter()
                .any(|h| h.card() == CardId::new(COPY_FROM_HAND)),
            "the chosen card stays in hand"
        );
        assert_eq!(
            g.player(Seat::Second).life,
            19,
            "the enter trigger deals 1; the fanfare does not deal 5"
        );
    }

    /// 場が埋まっているとき、手札からのコピーは出た直後に消滅する [rule:zones.board-overflow-created]。
    #[test]
    fn a_copy_from_hand_is_banished_when_the_board_is_full() {
        let db = hand_copy_db();
        let mut g = setup(&db, &[COPY_HAND_TO_BOARD, COPY_FROM_HAND]);
        player_mut(&mut g, Seat::First).board = (0..5).map(|i| unit(600 + i, 1, 1)).collect();
        play(&mut g, &db, 0);
        g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
        let me = g.player(Seat::First);
        assert_eq!(me.board.len(), 5, "no room for the copy");
        assert_eq!(
            me.banished,
            vec![CardId::new(COPY_FROM_HAND)],
            "the copy is banished at once"
        );
        assert_eq!(me.cards_created, 1, "the copy was created and banished");
    }
}

mod effect_steps {
    use crate::cards::effect_steps::*;

    use cardsim_core::{Action, Seat};

    // ----- このカードのコピーを場に出す ---------------------------------

    /// 場に出すコピーの「これが場に出たとき」も働き、場の上限まで連鎖する [rule:copy.self-to-board]。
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
