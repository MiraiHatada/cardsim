//! 盤面のハッシュ。

mod counted_values {
    use crate::cards::counted_values::*;

    use cardsim_core::{CardId, Seat};

    // ----- 状態の追加が盤面のハッシュに入る ----------------------------------

    #[test]
    fn the_new_records_are_part_of_the_state_hash() {
        let db = counted_values_db();
        let g = start(&db, &[1, 2, 3, 4]);
        let base = g.state_hash();
        let mut a = g.clone();
        player_mut(&mut a, Seat::First)
            .tally
            .destroyed_followers_this_turn
            .push(CardId::new(SHIKIGAMI_A));
        assert_ne!(
            a.state_hash(),
            base,
            "this turn's record of destroyed followers"
        );
        let mut b = g.clone();
        player_mut(&mut b, Seat::Second)
            .tally
            .follower_attacked_this_turn = true;
        assert_ne!(
            b.state_hash(),
            base,
            "whether a follower attacked this turn"
        );
    }
}

mod effect_steps {
    use crate::cards::effect_steps::*;

    use cardsim_core::Seat;

    // ----- 足した状態が盤面のハッシュに入る -------------------------------------

    #[test]
    fn the_opponent_turn_cost_change_is_part_of_the_state_hash() {
        let db = effect_steps_db();
        let g = start(&db, &[1, 2, 3, 4]);
        let base = g.state_hash();
        let mut a = g.clone();
        player_mut(&mut a, Seat::Second).hand[0]
            .state_mut()
            .cost
            .grant(Seat::First, 1, 0);
        assert_ne!(
            a.state_hash(),
            base,
            "the until-the-opponent's-turn-end cost change"
        );
        let mut b = g.clone();
        player_mut(&mut b, Seat::Second).hand[0]
            .state_mut()
            .cost
            .grant(Seat::Second, 1, 0);
        assert_ne!(b.state_hash(), base, "the expiry seat");
        assert_ne!(
            a.state_hash(),
            b.state_hash(),
            "the same cost change with a different expiry seat"
        );
    }
}

mod splits_and_transforms {
    use crate::cards::splits_and_transforms::*;

    use cardsim_core::{Action, LeaderMarks, Pick, Seat};

    // ----- 足した状態が盤面のハッシュに入る -------------------------------------

    #[test]
    fn the_new_states_are_part_of_the_state_hash() {
        let db = splits_and_transforms_db();
        let g = start(&db, &[1, 2, 3, 4]);
        let base = g.state_hash();
        let mut a = g.clone();
        player_mut(&mut a, Seat::First)
            .leader_marks
            .add(LeaderMarks::BARRIER);
        assert_ne!(a.state_hash(), base, "the leader's barrier");
        let mut first_box = g.clone();
        player_mut(&mut first_box, Seat::First).leader_marks.grant(
            Seat::First,
            LeaderMarks::DAMAGE_CAP_0,
            LeaderMarks::NONE,
        );
        let mut second_box = g.clone();
        player_mut(&mut second_box, Seat::First).leader_marks.grant(
            Seat::Second,
            LeaderMarks::DAMAGE_CAP_0,
            LeaderMarks::NONE,
        );
        assert_ne!(
            first_box.state_hash(),
            second_box.state_hash(),
            "the same leader mark in a different expiry seat"
        );
        let mut b = g.clone();
        player_mut(&mut b, Seat::First).deck[0]
            .state_mut()
            .deck_cost_add = -3;
        assert_ne!(b.state_hash(), base, "the deck cost change");
        // 手札に付与した【ラストワード】（(card:10272310) で実際に付与する）。
        let mut g = start(&db, &[ICAROS, ARTIFACT, 8]);
        g.step(&db, Action::Play { hand: 0 }).expect("play icaros");
        g.step(&db, Action::Choose(Pick::Hand(0)))
            .expect("choose the artifact");
        let granted = g.state_hash();
        let mut without = g.clone();
        player_mut(&mut without, Seat::First).hand[0]
            .state_mut()
            .granted = None;
        assert_ne!(
            without.state_hash(),
            granted,
            "the last words granted to a hand card"
        );
    }
}

mod hash_cases {
    use crate::common::*;
    use cardsim_core::{Action, Seat};

    #[test]
    fn same_game_hashes_the_same_and_a_clone_keeps_the_hash() {
        let db = db();
        let a = build_game(&db, [deck(1, 20), deck(2, 20)], 7);
        let b = build_game(&db, [deck(1, 20), deck(2, 20)], 7);
        assert_eq!(a, b);
        assert_eq!(a.state_hash(), b.state_hash());
        assert_eq!(a.clone().state_hash(), a.state_hash());
    }

    #[test]
    fn another_deck_gives_another_hash() {
        let db = db();
        let a = build_game(&db, [deck(1, 20), deck(2, 20)], 7);
        let c = build_game(&db, [deck(1, 20), deck(3, 20)], 7);
        assert_ne!(a.state_hash(), c.state_hash());
    }

    #[test]
    fn an_action_changes_the_hash() {
        let db = db();
        let mut game = build_game(&db, [deck(1, 20), deck(2, 20)], 7);
        let before = game.state_hash();
        game.step(&db, Action::EndTurn).expect("end the turn");
        assert_ne!(game.state_hash(), before);
    }

    #[test]
    fn a_changed_public_field_changes_the_hash() {
        let db = db();
        let mut game = build_game(&db, [deck(1, 20), deck(2, 20)], 7);
        let before = game.state_hash();
        game.players[Seat::First.index()].life -= 1;
        assert_ne!(game.state_hash(), before);
    }

    #[test]
    fn the_deck_hash_does_not_depend_on_the_order() {
        let db = db();
        let mut game = build_game(&db, [deck(1, 20), deck(2, 20)], 7);
        let before = game.state_hash();
        let reversed: Vec<_> = player_mut(&mut game, Seat::First)
            .deck
            .cards()
            .iter()
            .rev()
            .cloned()
            .collect();
        player_mut(&mut game, Seat::First).deck = reversed.into();
        assert_eq!(
            game.state_hash(),
            before,
            "the same cards in another order are the same deck"
        );
    }

    #[test]
    fn detaching_with_another_seed_keeps_the_board_hash() {
        let db = db();
        let mut deck_b = deck(2, 10);
        deck_b.extend(deck(3, 10));
        let game = build_game(&db, [deck(1, 20), deck_b], 7);
        let mut detached = game.clone();
        detached.detach_with_seed(8);
        // 乱数の状態は再生で作れないので、盤面のハッシュに入れない。
        assert_eq!(game.state_hash(), detached.state_hash());
    }
}

mod up_to_ids {
    //! 番号の違いを消したハッシュ（`state_hash_up_to_ids`）。番号の付け替えだけなら同じ値、ほかの違いがあれば違う値になる。

    use crate::common::{build_game, db, deck, make_unit_with_id, player_mut};

    use cardsim_core::effect::{ChoiceFilter, Target, Trigger};
    use cardsim_core::{
        Ability, Action, CardDb, CardDef, CardId, CardKind, Effect, Game, InstanceId, Keywords,
        Phase, ReserveCard, Seat, Unit,
    };

    /// 相手の場のフォロワー2枚を選んで破壊するスペル。
    const DESTROY_TWO: u32 = 100;

    fn spell_db() -> CardDb {
        let mut db = db();
        db.insert(CardDef {
            id: CardId::new(DESTROY_TWO),
            name: "destroy two".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![
                Ability::new(Trigger::Spell, Effect::Destroy(Target::AllChosen))
                    .choose(ChoiceFilter::EnemyFollower, 2),
            ],
            ..Default::default()
        });
        db
    }

    fn card(id: u32, card: u32) -> ReserveCard {
        ReserveCard::new(InstanceId(id), CardId::new(card))
    }

    fn unit(id: u32, card: u32) -> Unit {
        make_unit_with_id(
            InstanceId(id),
            card,
            CardKind::Follower,
            1,
            1,
            Keywords::NONE,
            0,
        )
    }

    /// 手札・山札・場のどれにも、中身が同じ2枚がある局面。
    fn position(db: &CardDb) -> Game {
        let mut game = build_game(db, [deck(1, 40), deck(2, 40)], 1);
        let first = player_mut(&mut game, Seat::First);
        first.hand = vec![card(100, DESTROY_TWO), card(101, 1), card(102, 1)];
        first.deck = vec![card(103, 1), card(104, 1), card(105, 2)].into();
        first.board = vec![unit(106, 1), unit(107, 2)];
        let second = player_mut(&mut game, Seat::Second);
        second.hand = vec![card(110, 1)];
        second.deck = vec![card(111, 1)].into();
        second.board = vec![unit(112, 1), unit(113, 1)];
        game
    }

    fn changed(game: &Game, change: impl FnOnce(&mut Game)) -> Game {
        let mut game = game.clone();
        change(&mut game);
        game
    }

    fn first(game: &mut Game) -> &mut cardsim_core::Player {
        player_mut(game, Seat::First)
    }

    #[test]
    fn renumbering_and_reordering_the_deck_keep_the_key() {
        let db = spell_db();
        let base = position(&db);
        let mut base_with_copy = base.clone();
        first(&mut base_with_copy).board[0].copy_source = InstanceId(101);

        let renumbered = changed(&base_with_copy, |g| {
            let player = first(g);
            player.hand[0].id = InstanceId(900);
            player.hand[1].id = InstanceId(7);
            player.hand[2].id = InstanceId(800);
            player.board[0].id = InstanceId(101);
            player.board[0].copy_source = InstanceId(7);
            player.board[1].id = InstanceId(100);
            let mut cards: Vec<ReserveCard> = player.deck.iter().cloned().collect();
            cards.reverse();
            cards[0].id = InstanceId(3);
            player.deck = cards.into();
        });
        assert_ne!(renumbered.state_hash(), base_with_copy.state_hash());
        assert_eq!(
            renumbered.state_hash_up_to_ids(),
            base_with_copy.state_hash_up_to_ids()
        );
    }

    #[test]
    fn a_single_difference_changes_the_key() {
        let db = spell_db();
        let base = position(&db);
        let hidden = InstanceId(InstanceId::hidden_base(Seat::First) + 1);
        let other_hidden = InstanceId(InstanceId::hidden_base(Seat::Second) + 1);
        let changes: [(&str, Game); 9] = [
            ("life", changed(&base, |g| first(g).life -= 1)),
            ("cemetery", changed(&base, |g| first(g).cemetery += 1)),
            ("hand order", changed(&base, |g| first(g).hand.swap(0, 1))),
            ("board order", changed(&base, |g| first(g).board.swap(0, 1))),
            (
                "an attack made",
                changed(&base, |g| first(g).board[0].attacks = 1),
            ),
            (
                "a copy of a hand card",
                changed(&base, |g| {
                    first(g).board[0].copy_source = InstanceId::HAND_COPY;
                }),
            ),
            (
                "an id only the owner knows",
                changed(&base, |g| first(g).hand[1].id = hidden),
            ),
            (
                "the other owner",
                changed(&base, |g| first(g).hand[1].id = other_hidden),
            ),
            (
                "a card in the deck",
                changed(&base, |g| {
                    let mut cards: Vec<ReserveCard> = first(g).deck.iter().cloned().collect();
                    cards[0] = card(103, 2);
                    first(g).deck = cards.into();
                }),
            ),
        ];
        let mut keys = vec![("unchanged", base.state_hash_up_to_ids())];
        for (name, game) in changes {
            let key = game.state_hash_up_to_ids();
            for &(other, seen) in &keys {
                assert_ne!(key, seen, "{name} and {other}");
            }
            keys.push((name, key));
        }
    }

    #[test]
    fn which_of_two_identical_cards_is_copied_changes_the_key() {
        let db = spell_db();
        let base = position(&db);
        let copying = |source: u32| {
            changed(&base, |g| {
                first(g).board[0].copy_source = InstanceId(source);
            })
            .state_hash_up_to_ids()
        };
        // 手札は並びに意味があるので、左の札のコピーと右の札のコピーは違う局面。
        assert_ne!(copying(101), copying(102));
        // 山札は順の無い集まりで、中身が同じ札はどちらを指しても同じ局面。
        assert_eq!(copying(103), copying(104));
        assert_ne!(copying(103), copying(105), "another card in the deck");
        assert_ne!(copying(103), copying(101), "the deck and the hand");
    }

    #[test]
    fn which_of_two_identical_followers_is_chosen_changes_the_key() {
        let db = spell_db();
        let mut game = position(&db);
        game.step(&db, Action::Play { hand: 0 })
            .expect("the spell can be played");
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        let picks: Vec<Action> = game
            .legal_actions(&db)
            .into_iter()
            .filter(|action| matches!(action, Action::Choose(_)))
            .collect();
        assert_eq!(picks.len(), 2);
        let [left, right] = [picks[0], picks[1]].map(|pick| {
            let mut game = game.clone();
            game.step(&db, pick).expect("a legal pick");
            assert_eq!(game.phase, Phase::Choosing(Seat::First));
            game.state_hash_up_to_ids()
        });
        assert_ne!(left, right);
    }
}
