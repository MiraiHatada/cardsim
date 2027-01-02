//! カードの移動（手札に戻す・手札から場に出す・手札をデッキに戻す・デッキから場に出す）。

mod deck_changes {
    use crate::cards::deck_changes::*;

    use cardsim_core::{Action, CardId, Keywords, Pick, Seat};

    // 手札からデッキに戻したカードは、かかっている効果を一切引き継ぐ [rule:hand-to-deck.keeps]。
    // 攻撃力・体力・コストの変化が、引き直したカードに残っている。
    #[test]
    fn hand_to_deck_keeps_stat_and_cost_changes() {
        let db = deck_db();
        let mut g = setup(&db, &[TO_DECK]);
        player_mut(&mut g, Seat::First).deck.clear();
        let mut target = make_hand_card(950, 2);
        target.state_mut().atk_mod = 3;
        target.state_mut().life_mod = 1;
        target.state_mut().cost = cardsim_core::Timed::settled(-1);
        player_mut(&mut g, Seat::First).hand.push(target);

        play(&mut g, &db, 0);
        g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
        assert!(
            g.player(Seat::First).hand.is_empty(),
            "returned to the deck"
        );
        assert_eq!(g.player(Seat::First).deck.len(), 1);

        // 次の自分のターンにまた引く。
        end_turns(&mut g, &db, 2);
        let me = g.player(Seat::First);
        let h = &me.hand[0];
        assert_eq!(h.card(), CardId::new(2));
        assert_eq!(
            (h.state().atk_mod, h.state().life_mod),
            (3, 1),
            "changes are kept"
        );
        assert_eq!(h.cost(db.get(h.card())), 1, "cost 2 - 1 is kept");
        // 同一性は手札とデッキをまたいでカードについていくので、処理待ちの【スペルブースト時】はスペルがデッキに戻したカードを見つけられる。
        assert_eq!(h.id, test_id(950), "a returned card keeps its identity");
    }

    // 手札をすべてデッキに戻す効果でも変更は残る [rule:hand-to-deck.keeps]。
    #[test]
    fn hand_all_to_deck_keeps_changes() {
        let db = deck_db();
        let mut g = setup(&db, &[ALL_TO_DECK]);
        player_mut(&mut g, Seat::First).deck.clear();
        let mut target = make_hand_card(950, 2);
        target.state_mut().atk_mod = 2;
        target.state_mut().keywords = Keywords::WARD;
        player_mut(&mut g, Seat::First).hand.push(target);

        play(&mut g, &db, 0);
        assert!(g.player(Seat::First).hand.is_empty());
        end_turns(&mut g, &db, 2);

        let h = &g.player(Seat::First).hand[0];
        assert_eq!(h.card(), CardId::new(2));
        assert_eq!(h.state().atk_mod, 2);
        assert!(h.state().keywords.contains(Keywords::WARD));
    }

    // デッキに戻したカードの変更は、デッキから場に出しても持ち込む。
    // 手札からプレイしたときと同じく、攻撃力・体力・キーワードの変更を持ち込む [rule:hand-to-deck.keeps]。
    #[test]
    fn summon_from_deck_brings_in_hand_changes() {
        let db = deck_db();
        let mut g = setup(&db, &[TO_DECK, SUMMON]);
        player_mut(&mut g, Seat::First).deck.clear();
        let mut target = make_hand_card(950, 2);
        target.state_mut().atk_mod = 2;
        target.state_mut().life_mod = 1;
        target.state_mut().keywords = Keywords::WARD;
        player_mut(&mut g, Seat::First).hand.push(target);

        play(&mut g, &db, 0);
        g.step(&db, Action::Choose(Pick::Hand(1))).unwrap();
        play(&mut g, &db, 0);

        let u = &g.player(Seat::First).board[0];
        assert_eq!(u.card, CardId::new(2));
        assert_eq!((u.atk, u.life), (4, 3), "2/2 with +2/+1");
        assert!(u.keywords.contains(Keywords::WARD), "granted keyword kept");
    }

    // 「元のコスト4以下」の消滅は、コストを半分にしたデッキでも印刷されたコストで判定する [rule:cond.original-cost] [rule:cond.original-cost-deck]。
    #[test]
    fn banishing_by_original_cost_ignores_a_halved_deck_cost() {
        let db = deck_db();
        let mut g = setup(&db, &[HALVE, BANISH_ORIGINAL]);
        let d = vec![deck_card(&mut g, BIG7), deck_card(&mut g, 1)];
        player_mut(&mut g, Seat::First).deck = d.into();

        play(&mut g, &db, 0);
        play(&mut g, &db, 0);

        let me = g.player(Seat::First);
        assert_eq!(me.banished, vec![CardId::new(1)], "only the cost 1 card");
        assert_eq!(me.deck.len(), 1);
        assert_eq!(me.deck[0].card(), CardId::new(BIG7));
        assert_eq!(
            deck_costs(&db, &g, Seat::First),
            vec![(BIG7, 4)],
            "the current cost is halved, the original cost is 7"
        );
    }

    // 「元のコスト5以上」のドローも、コストを半分にしたデッキでは印刷されたコストで選ぶ [rule:cond.original-cost] [rule:cond.original-cost-deck]。
    #[test]
    fn drawing_by_original_cost_ignores_a_halved_deck_cost() {
        let db = deck_db();
        let mut g = setup(&db, &[HALVE, DRAW_ORIGINAL]);
        let d = vec![deck_card(&mut g, BIG7)];
        player_mut(&mut g, Seat::First).deck = d.into();

        play(&mut g, &db, 0);
        play(&mut g, &db, 0);

        assert_eq!(
            g.player(Seat::First)
                .hand
                .iter()
                .map(|h| h.card().raw())
                .collect::<Vec<_>>(),
            vec![BIG7],
            "drawn by the original cost 7"
        );
    }

    // 山札の Vec の並びを逆にしても、消滅させる順・残る山札・盤面のハッシュは同じ。
    // デッキの並びは結果を変えない [rule:deck.hidden-order]。
    #[test]
    fn banishing_does_not_depend_on_the_deck_vector_order() {
        let db = deck_db();
        let run = |reverse: bool| {
            let mut g = setup(&db, &[BANISH_ORIGINAL]);
            let mut cards = vec![
                deck_card(&mut g, 1),
                deck_card(&mut g, BIG7),
                deck_card(&mut g, 2),
            ];
            if reverse {
                cards.reverse();
            }
            player_mut(&mut g, Seat::First).deck = cards.into();
            play(&mut g, &db, 0);
            g
        };
        let a = run(false);
        let b = run(true);
        assert_eq!(
            a.player(Seat::First).banished,
            vec![CardId::new(1), CardId::new(2)],
            "the banished cards are in content order"
        );
        assert_eq!(
            a.player(Seat::First).banished,
            b.player(Seat::First).banished
        );
        assert_eq!(a.state_hash(), b.state_hash());
    }

    // デッキの並びは結果を変えない [rule:deck.hidden-order]。
    #[test]
    fn replacing_does_not_depend_on_the_deck_vector_order() {
        let db = deck_db();
        let run = |reverse: bool| {
            let mut g = setup(&db, &[REPLACE]);
            let mut cards = vec![
                deck_card(&mut g, 1),
                deck_card(&mut g, BIG7),
                deck_card(&mut g, 2),
            ];
            if reverse {
                cards.reverse();
            }
            player_mut(&mut g, Seat::First).deck = cards.into();
            play(&mut g, &db, 0);
            g
        };
        let a = run(false);
        let b = run(true);
        assert_eq!(
            a.player(Seat::First).banished,
            vec![CardId::new(1), CardId::new(2), CardId::new(BIG7)],
            "the banished cards are in content order"
        );
        assert_eq!(
            a.player(Seat::First).banished,
            b.player(Seat::First).banished
        );
        assert_eq!(a.state_hash(), b.state_hash());
    }
}

mod zone_moves {
    use crate::cards::zone_moves::*;

    use cardsim_core::{Action, CardId, Evolution, Keywords, Pick, Seat, ViewEvent};

    #[test]
    fn summon_from_deck_takes_distinct_matching_cards_without_fanfare() {
        let db = stat_up_and_copy_db();
        let mut g = setup(&db, &[325]);
        // デッキはコスト2以下に絞る。`FANFARE_PING` 3枚のうち1枚とカード2が出て、カード11（コスト4）は適合しない。
        set_deck(
            &mut g,
            Seat::First,
            &[11, FANFARE_PING, FANFARE_PING, FANFARE_PING, 2],
        );
        play(&mut g, &db, 0);
        let me = g.player(Seat::First);
        let mut cards: Vec<u32> = me.board.iter().map(|u| u.card.raw()).collect();
        cards.sort_unstable();
        assert_eq!(cards, vec![2, FANFARE_PING]);
        assert_eq!(me.deck.len(), 3);
        assert_eq!(g.player(Seat::Second).life, 20, "no fanfare");
    }

    // ----- 手札に戻す ------------------------------------------------------------

    // 手札に戻したカードはダメージや効果を引き継がない [rule:bounce.reset]。
    #[test]
    fn returned_unit_comes_back_fresh() {
        let db = mech_db();
        let mut g = setup(&db, &[BOUNCE_ENEMY]);
        let mut u = unit(500, 2, 1);
        u.atk_parts = cardsim_core::Timed::settled(5);
        u.refresh_atk();
        u.evolution = Evolution::Evolved;
        u.keyword_parts = cardsim_core::Timed::settled(Keywords::WARD);
        u.refresh_keywords();
        player_mut(&mut g, Seat::Second).board = vec![u];
        let hand = g.player(Seat::Second).hand.len();
        play(&mut g, &db, 0);
        g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
        let opp = g.player(Seat::Second);
        assert!(opp.board.is_empty());
        assert_eq!(opp.hand.len(), hand + 1);
        let h = opp.hand.last().unwrap();
        assert_eq!(h.card(), CardId::new(2));
        assert_eq!(
            (
                h.state().atk_mod,
                h.state().life_mod,
                h.state().cost.permanent()
            ),
            (0, 0, 0)
        );
    }

    #[test]
    fn full_hand_sends_the_returned_card_to_the_cemetery_without_last_words() {
        let db = mech_db();
        let mut g = setup(&db, &[BOUNCE_ENEMY]);
        let opp = player_mut(&mut g, Seat::Second);
        opp.board = vec![unit(500, LW_DRAW, 2)];
        opp.hand = (0..9).map(|i| make_hand_card(800 + i, 1)).collect();
        let deck = opp.deck.len();
        play(&mut g, &db, 0);
        let moments = g
            .step_recording(&db, Action::Choose(Pick::Enemy(0)))
            .expect("choose the enemy follower");
        let opp = g.player(Seat::Second);
        assert!(opp.board.is_empty());
        assert!(
            moments.iter().any(|moment| matches!(
                moment.event,
                ViewEvent::SentToCemetery { card, .. } if card == CardId::new(LW_DRAW)
            )),
            "the returned card goes to the cemetery"
        );
        assert_eq!(opp.cemetery, 1);
        assert_eq!(opp.deck.len(), deck, "last words did not draw");
    }

    // ----- 手札から場に出す ------------------------------------------------------

    // 「その中の…すべてを自分の場に出す」 [rule:draw.summon-drawn]。引いたカードだけが「その中」。
    #[test]
    fn put_on_board_takes_only_the_cards_drawn_in_the_same_sentence() {
        let db = mech_db();
        let mut g = setup(&db, &[DRAW_PUT, FOREST_FOLLOWER]);
        // デッキにはエルフのフォロワーとそうでないフォロワーが1枚ずつ。どちらの順に引いても、場に出るのはエルフだけ。
        set_deck(&mut g, Seat::First, &[FOREST_FOLLOWER, FANFARE_PING]);
        play(&mut g, &db, 0);
        let me = g.player(Seat::First);
        assert_eq!(me.board.len(), 1);
        assert_eq!(
            me.board[0].card,
            CardId::new(FOREST_FOLLOWER),
            "the drawn forest follower enters"
        );
        assert_eq!(g.player(Seat::Second).life, 20, "it was not played");
        assert_eq!(me.tally.followers_entered, 1, "it did enter the board");
        let hand: Vec<u32> = me.hand.iter().map(|h| h.card().raw()).collect();
        assert_eq!(
            hand,
            vec![FOREST_FOLLOWER, FANFARE_PING],
            "the card already in hand is not among the drawn cards"
        );
    }

    // 場が5枚で埋まっていれば、引いたカードは場に出ず手札に残る [rule:zones.board-overflow-kept]。
    #[test]
    fn put_on_board_leaves_the_drawn_card_in_hand_when_the_board_is_full() {
        let db = mech_db();
        let mut g = setup(&db, &[DRAW_PUT]);
        player_mut(&mut g, Seat::First).board = (0..5).map(|i| unit(600 + i, 1, 1)).collect();
        set_deck(&mut g, Seat::First, &[FOREST_FOLLOWER, FOREST_FOLLOWER]);
        play(&mut g, &db, 0);
        let me = g.player(Seat::First);
        assert_eq!(me.board.len(), 5);
        let hand: Vec<u32> = me.hand.iter().map(|h| h.card().raw()).collect();
        assert_eq!(hand, vec![FOREST_FOLLOWER, FOREST_FOLLOWER]);
        assert!(me.banished.is_empty(), "they stay in hand");
    }

    #[test]
    fn a_burned_drawn_card_is_not_put_on_the_board() {
        let db = mech_db();
        let mut g = setup(&db, &[]);
        player_mut(&mut g, Seat::First).board = vec![unit(600, DRAW_PUT_END, 1)];
        player_mut(&mut g, Seat::First).hand = (0..9).map(|i| make_hand_card(800 + i, 8)).collect();
        set_deck(&mut g, Seat::First, &[FOREST_FOLLOWER, FOREST_FOLLOWER]);
        g.step(&db, Action::EndTurn).expect("end the turn");
        let me = g.player(Seat::First);
        assert_eq!(me.board.len(), 1, "nothing was put");
        assert_eq!(me.hand.len(), 9, "both drawn cards were burned");
        assert_eq!(me.cemetery, 2);
        assert_eq!(g.player(Seat::Second).life, 20);
    }

    // 手札から場に出すのはプレイではなく、ファンファーレも働かずコンボも増えない [rule:enter.fanfare-play-only]。
    #[test]
    fn put_from_hand_is_not_a_play() {
        let db = mech_db();
        let mut g = setup(&db, &[PUT, FANFARE_PING]);
        play(&mut g, &db, 0);
        g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
        let me = g.player(Seat::First);
        assert_eq!(me.board.len(), 1);
        assert_eq!(me.board[0].card, CardId::new(FANFARE_PING));
        assert_eq!(g.player(Seat::Second).life, 20, "no fanfare");
        assert_eq!(me.combo, 1, "only the spell was played");
        assert_eq!(me.tally.followers_entered, 1, "it did enter the board");
    }

    // 場が5枚で埋まっていれば、手札から出そうとしたカードは手札に残る [rule:zones.board-overflow-kept]。
    #[test]
    fn put_from_hand_onto_a_full_board_leaves_the_card_in_hand() {
        let db = mech_db();
        let mut g = setup(&db, &[PUT, FANFARE_PING]);
        player_mut(&mut g, Seat::First).board = (0..5).map(|i| unit(600 + i, 1, 1)).collect();
        play(&mut g, &db, 0);
        g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
        let me = g.player(Seat::First);
        assert_eq!(me.board.len(), 5);
        assert_eq!(me.hand.len(), 1);
        assert!(me.banished.is_empty());
    }

    // 手札の左から出る [rule:order.multi-enter]。
    #[test]
    fn put_from_hand_puts_the_chosen_cards_out_in_hand_order() {
        let db = mech_db();
        let mut g = setup(&db, &[PUT_TWO, FANFARE_PING, 2]);
        // 手札の右から選ぶ。
        play(&mut g, &db, 0);

        g.step(&db, Action::Choose(Pick::Hand(1))).unwrap();
        g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
        let cards: Vec<u32> = g
            .player(Seat::First)
            .board
            .iter()
            .map(|u| u.card.raw())
            .collect();
        assert_eq!(cards, vec![FANFARE_PING, 2]);
    }

    #[test]
    fn put_from_hand_keeps_the_cards_that_do_not_fit_in_hand_order() {
        let db = mech_db();
        let mut g = setup(&db, &[PUT_TWO, FANFARE_PING, 2]);
        player_mut(&mut g, Seat::First).board = (0..4).map(|i| unit(600 + i, 1, 1)).collect();
        // 手札の右から選ぶ。
        play(&mut g, &db, 0);
        g.step(&db, Action::Choose(Pick::Hand(1))).unwrap();
        g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
        let me = g.player(Seat::First);
        assert_eq!(me.board.len(), 5);
        assert_eq!(
            me.board[4].card,
            CardId::new(FANFARE_PING),
            "the left one enters"
        );
        assert_eq!(me.hand.len(), 1);
        assert_eq!(me.hand[0].card(), CardId::new(2), "the other stays in hand");
        assert!(me.banished.is_empty());
    }

    // 場が5枚で埋まったら、それ以上のカードはデッキに残る [rule:zones.board-overflow-kept]。
    #[test]
    fn summon_from_deck_onto_a_full_board_leaves_the_rest_in_the_deck() {
        let db = stat_up_and_copy_db();
        let mut g = setup(&db, &[325]);
        let deck = vec![deck_card(&mut g, FANFARE_PING), deck_card(&mut g, 2)];
        let me = player_mut(&mut g, Seat::First);
        me.board = (0..4).map(|i| unit(600 + i, 1, 1)).collect();
        me.deck = deck.into();
        play(&mut g, &db, 0);
        let me = g.player(Seat::First);
        assert_eq!(me.board.len(), 5);
        assert_eq!(me.deck.len(), 1, "the second one did not come out");
        assert!(me.banished.is_empty());
    }

    // ----- 手札をデッキに戻す ----------------------------------------------------

    #[test]
    fn hand_to_deck_moves_the_card_into_the_deck() {
        let db = mech_db();
        let mut g = setup(&db, &[TO_DECK, LW_DRAW]);
        let deck = g.player(Seat::First).deck.len();
        play(&mut g, &db, 0);
        g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
        let me = g.player(Seat::First);
        assert!(me.hand.is_empty());
        assert_eq!(me.deck.len(), deck + 1);
        assert!(me.deck.iter().any(|h| h.card() == CardId::new(LW_DRAW)));
    }
}

mod deck_cards {
    use crate::cards::deck_cards::*;

    use cardsim_core::{Action, Seat};

    // ----- デッキの重複を1枚ずつに -------------------------------------

    #[test]
    fn the_slate_dedupes_the_deck_by_card_id_without_touching_the_cemetery() {
        // (card:10303210): デッキで重複しているカードを1枚ずつ残して消滅させる。
        // 消滅なので墓場も増えず、ラストワードも働かない [rule:deck.dedupe]。
        let db = deck_cards_db();
        let mut g = start(
            &db,
            &[SLATE],
            &[
                FOLLOWER_1, FOLLOWER_2, FOLLOWER_1, FOLLOWER_2, FOLLOWER_2, FOLLOWER_3,
            ],
        );
        let cemetery_before = g.player(Seat::First).cemetery;
        g.step(&db, Action::Play { hand: 0 }).expect("play slate");
        let me = g.player(Seat::First);
        assert_eq!(
            hand_cards(&g, Seat::Second).len(),
            4,
            "the opponent's (opening) hand is unchanged"
        );
        let mut cards: Vec<u32> = me.deck.iter().map(|h| h.card().raw()).collect();
        cards.sort_unstable();
        assert_eq!(
            cards,
            vec![FOLLOWER_1, FOLLOWER_2, FOLLOWER_3],
            "one per card ID"
        );
        let mut gone: Vec<u32> = me.banished.iter().map(|c| c.raw()).collect();
        gone.sort_unstable();
        let mut expected = vec![FOLLOWER_1, FOLLOWER_2, FOLLOWER_2];
        expected.sort_unstable();
        assert_eq!(gone, expected, "the 3 extra cards are banished");
        assert_eq!(
            me.cemetery, cemetery_before,
            "banishing does not add to the cemetery"
        );
    }
}

mod discards {
    use crate::cards::zone_moves::*;

    use cardsim_core::{Action, Phase, Seat, ViewEvent};

    fn hand_cards(g: &cardsim_core::Game) -> Vec<u32> {
        g.player(Seat::First)
            .hand
            .iter()
            .map(|h| h.card().raw())
            .collect()
    }

    // ランダムに捨てるスペルは選択をしないので、捨てる手札が無くてもプレイできる [rule:discard.random-spell]。
    #[test]
    fn a_random_discard_spell_is_playable_with_an_empty_hand() {
        let db = discard_db();
        let mut g = setup(&db, &[DISCARD_RANDOM_ANY]);
        assert!(
            g.legal_actions(&db).contains(&Action::Play { hand: 0 }),
            "no choice is required before playing"
        );
        let moments = g
            .step_recording(&db, Action::Play { hand: 0 })
            .expect("the spell is playable with nothing else in hand");
        assert_eq!(g.phase, Phase::Main(Seat::First));
        assert_eq!(g.player(Seat::First).cemetery, 1, "only the spell");
        assert_eq!(
            g.player(Seat::Second).life,
            20,
            "nothing was discarded, so the follow-up did not work"
        );
        assert!(
            !moments
                .iter()
                .any(|m| matches!(m.event, ViewEvent::Discarded { .. })),
            "no card was discarded"
        );
    }

    // 手札の証拠アミュレットをすべて捨てる。枚数はXに数える [rule:discard.hand-clue] [rule:discard.graveyard]。
    #[test]
    fn discarding_all_clues_leaves_the_other_cards_and_counts_them() {
        let db = discard_db();
        let mut g = setup(
            &db,
            &[DISCARD_ALL_CLUES, CLUE_AMULET, CLUE_AMULET, PLAIN_AMULET],
        );
        play(&mut g, &db, 0);

        assert_eq!(hand_cards(&g), vec![PLAIN_AMULET]);
        assert_eq!(
            g.player(Seat::Second).life,
            18,
            "X = the two discarded clues"
        );
        let me = g.player(Seat::First);
        assert_eq!(me.cemetery, 3, "the spell and the two clues");
    }

    // 証拠アミュレットが無ければ、捨てず、続きの1ダメージも働かない [rule:discard.random-clue-then]。
    #[test]
    fn discarding_a_random_clue_does_nothing_without_one() {
        let db = discard_db();
        let mut g = setup(&db, &[DISCARD_ONE_CLUE, PLAIN_AMULET]);
        play(&mut g, &db, 0);

        assert_eq!(hand_cards(&g), vec![PLAIN_AMULET]);
        assert_eq!(g.player(Seat::First).cemetery, 1, "only the spell");
        assert_eq!(
            g.player(Seat::Second).life,
            20,
            "the follow-up does not work without a candidate"
        );
        assert_eq!(g.phase, cardsim_core::Phase::Main(Seat::First));
    }

    // 証拠アミュレットが2種類あれば、その中の1枚だけを捨て、続きの1ダメージが働く [rule:discard.random-clue-then] [rule:discard.graveyard]。
    // 複数の乱数の結果で、どちらの種類も捨てられうる。
    #[test]
    fn discarding_a_random_clue_works_the_follow_up_for_either_candidate() {
        let db = discard_db();
        let mut discarded = std::collections::BTreeSet::new();
        for seed in 1..=8u64 {
            let mut g = setup(
                &db,
                &[
                    DISCARD_ONE_CLUE,
                    CLUE_AMULET,
                    OTHER_CLUE_AMULET,
                    PLAIN_AMULET,
                ],
            );
            g.detach_with_seed(seed);
            play(&mut g, &db, 0);

            let hand = hand_cards(&g);
            assert_eq!(hand.len(), 2, "seed {seed}: one clue is discarded");
            assert!(hand.contains(&PLAIN_AMULET));
            let first = hand.contains(&CLUE_AMULET);
            let second = hand.contains(&OTHER_CLUE_AMULET);
            assert_ne!(first, second, "seed {seed}: exactly one clue kind stays");
            assert_eq!(
                g.player(Seat::First).cemetery,
                2,
                "seed {seed}: the spell and the discarded clue"
            );
            assert_eq!(
                g.player(Seat::Second).life,
                19,
                "seed {seed}: the follow-up damage works"
            );
            if first {
                discarded.insert(OTHER_CLUE_AMULET);
            } else {
                discarded.insert(CLUE_AMULET);
            }
        }
        assert_eq!(discarded.len(), 2, "either clue can be discarded");
    }

    /// どの捨て方でも、どのカードを捨てたかは持ち主だけに出す [rule:discard.hidden]。
    #[test]
    fn a_discarded_card_is_known_to_its_owner_only() {
        use cardsim_core::{
            Ability, Action, CardDef, CardId, CardKind, Effect, SeatSet, Trigger, ViewEvent,
        };

        const DISCARD_WHOLE_HAND: u32 = 335;
        const DISCARD_ALL_BUT_PLAIN: u32 = 336;
        let mut db = discard_db();
        for (id, effect) in [
            (DISCARD_WHOLE_HAND, Effect::DiscardHand),
            (
                DISCARD_ALL_BUT_PLAIN,
                Effect::DiscardHandExcept(CardId::new(PLAIN_AMULET)),
            ),
        ] {
            db.insert(CardDef {
                id: CardId::new(id),
                name: format!("discard test spell {id}"),
                kind: CardKind::Spell,
                cost: 1,
                abilities: vec![Ability::new(Trigger::Spell, effect)],
                ..Default::default()
            });
        }
        let known_to = SeatSet::of(Seat::First);
        for spell in [
            DISCARD_ONE_CLUE,
            DISCARD_ALL_CLUES,
            DISCARD_WHOLE_HAND,
            DISCARD_ALL_BUT_PLAIN,
        ] {
            let mut g = setup(&db, &[spell, CLUE_AMULET, PLAIN_AMULET]);
            let moments = g
                .step_recording(&db, Action::Play { hand: 0 })
                .expect("the spell is legal");
            let discarded: Vec<_> = moments
                .iter()
                .filter_map(|moment| match moment.event {
                    ViewEvent::Discarded {
                        seat: Seat::First,
                        card,
                    } => Some(card),
                    _ => None,
                })
                .collect();
            assert!(!discarded.is_empty(), "spell {spell}: a card is discarded");
            for card in discarded {
                assert_eq!(
                    card.known_to, known_to,
                    "spell {spell}: who sees the discarded card"
                );
            }
        }
    }

    /// 捨てられたときの能力が働いたカードだけは両者に分かる [rule:discard.hidden]。
    /// コストの条件が合わず何も起きなければ、捨てたカードも能力も持ち主だけに出す [rule:discard.idle-hidden]。
    #[test]
    fn a_card_that_works_when_discarded_is_known_to_both_players() {
        use cardsim_core::effect::{Cond, Event, Target};
        use cardsim_core::{
            Ability, CardDef, CardId, CardKind, Effect, SeatSet, Trigger, Watch, Zone,
        };

        const DISCARD_WHOLE_HAND: u32 = 335;
        const WORKING: u32 = 343;
        const COST_MET: u32 = 344;
        const COST_UNMET: u32 = 345;
        let damage = || Effect::Damage(Target::EnemyLeader, 1.into());
        let when_discarded =
            |effect| Ability::new(Watch::on(Event::Discarded).at(Zone::HAND), effect);
        let at_cost = |n| Effect::If(Cond::ThisCostIs(n), Box::new(damage()));
        let mut db = discard_db();
        for (id, ability) in [
            (
                DISCARD_WHOLE_HAND,
                Ability::new(Trigger::Spell, Effect::DiscardHand),
            ),
            (WORKING, when_discarded(damage())),
            (COST_MET, when_discarded(at_cost(1))),
            (COST_UNMET, when_discarded(at_cost(4))),
        ] {
            db.insert(CardDef {
                id: CardId::new(id),
                name: format!("discard test spell {id}"),
                kind: CardKind::Spell,
                cost: 1,
                abilities: vec![ability],
                ..Default::default()
            });
        }
        let mut g = setup(
            &db,
            &[
                DISCARD_WHOLE_HAND,
                PLAIN_AMULET,
                WORKING,
                COST_UNMET,
                COST_MET,
            ],
        );
        let moments = g
            .step_recording(&db, Action::Play { hand: 0 })
            .expect("the spell is legal");
        let discarded: Vec<(u32, SeatSet)> = moments
            .iter()
            .filter_map(|moment| match moment.event {
                ViewEvent::Discarded { card, .. } => Some((card.truth.raw(), card.known_to)),
                _ => None,
            })
            .collect();
        let owner = SeatSet::of(Seat::First);
        assert_eq!(
            discarded,
            [
                (PLAIN_AMULET, owner),
                (WORKING, SeatSet::ALL),
                (COST_UNMET, owner),
                (COST_MET, SeatSet::ALL),
            ]
        );
        let fired: Vec<(u32, SeatSet)> = moments
            .iter()
            .filter_map(|moment| match moment.event {
                ViewEvent::AbilityFired { card, .. } => Some((card.raw(), moment.known_to)),
                _ => None,
            })
            .collect();
        assert_eq!(
            fired,
            [
                (WORKING, SeatSet::ALL),
                (COST_UNMET, owner),
                (COST_MET, SeatSet::ALL),
            ]
        );
        assert_eq!(g.player(Seat::Second).life, 18);
    }

    // 選択順にかかわらず、手札の左から順に捨てる。捨てられたカードの能力も同じ順に働く [rule:discard.left-order]。
    #[test]
    fn discarded_cards_work_in_hand_order_not_selection_order() {
        use cardsim_core::effect::{Event, Target};
        use cardsim_core::{
            Ability, CardDef, CardId, CardKind, ChoiceFilter, Effect, Trigger, Watch, Zone,
        };

        const DISCARD_TWO: u32 = 340;
        const LEFT_DAMAGE: u32 = 341;
        const RIGHT_HEAL: u32 = 342;
        let mut db = discard_db();
        db.insert(CardDef {
            id: CardId::new(DISCARD_TWO),
            name: "discard two chosen cards".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![
                Ability::new(Trigger::Spell, Effect::Discard(0))
                    .choose(ChoiceFilter::AllyHandCard, 2),
            ],
            ..Default::default()
        });
        let discarded = |id: u32, effect: Effect| CardDef {
            id: CardId::new(id),
            name: format!("discarded order test {id}"),
            kind: CardKind::Spell,
            cost: 0,
            abilities: vec![Ability::new(
                Watch::on(Event::Discarded).at(Zone::HAND),
                effect,
            )],
            ..Default::default()
        };
        db.insert(discarded(
            LEFT_DAMAGE,
            Effect::Damage(Target::EnemyLeader, 5.into()),
        ));
        db.insert(discarded(
            RIGHT_HEAL,
            Effect::Heal(Target::EnemyLeader, 1.into()),
        ));
        let mut g = setup(&db, &[DISCARD_TWO, LEFT_DAMAGE, RIGHT_HEAL]);
        play(&mut g, &db, 0);
        g.step(&db, Action::Choose(cardsim_core::Pick::Hand(1)))
            .expect("choose the right card first");
        let moments = g
            .step_recording(&db, Action::Choose(cardsim_core::Pick::Hand(0)))
            .expect("choose the left card second");
        let order: Vec<u32> = moments
            .iter()
            .filter_map(|m| match m.event {
                ViewEvent::Discarded {
                    seat: Seat::First,
                    card,
                } => Some(card.truth.raw()),
                _ => None,
            })
            .collect();
        assert_eq!(
            order,
            vec![LEFT_DAMAGE, RIGHT_HEAL],
            "cards are discarded and trigger in hand order, not in the order they were chosen"
        );
        assert_eq!(
            g.player(Seat::Second).life,
            16,
            "left damage 5 then right heal 1: 20 - 5 + 1"
        );
    }
}
