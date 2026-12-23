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
