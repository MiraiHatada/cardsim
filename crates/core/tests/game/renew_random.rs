//! 分岐のときに乱数を作り直す `Game::renew_random` と、封を解く `Game::detach_with_seed`。

mod branching {
    use crate::cards::primitives::*;

    use cardsim_core::effect::Target;
    use cardsim_core::{Action, Effect, Game, Keywords, Phase, RandomValue, Seat};

    /// カードIDの並びを、同じIDごとにまとめて数える（山札の集まり）。
    fn sorted_cards(cards: &[cardsim_core::ReserveCard]) -> Vec<u32> {
        let mut ids: Vec<u32> = cards.iter().map(|card| card.card().raw()).collect();
        ids.sort_unstable();
        ids
    }

    /// 体力の減っているフォロワーの席と位置。
    fn damaged(game: &Game) -> Option<(Seat, usize)> {
        [Seat::First, Seat::Second].into_iter().find_map(|seat| {
            game.player(seat)
                .board
                .iter()
                .position(|unit| unit.life < unit.max_life)
                .map(|index| (seat, index))
        })
    }

    #[test]
    fn renewing_the_random_keeps_the_decks_and_changes_the_random_state() {
        let db = spell_db(
            Effect::Damage(Target::RandomEnemyFollowers(1), 1.into()),
            None,
        );
        let mut game = setup(&db, 1);
        enemy(
            &mut game,
            &[(500, 2, 5, Keywords::NONE), (501, 2, 5, Keywords::NONE)],
        );
        let cards =
            [Seat::First, Seat::Second].map(|seat| sorted_cards(game.player(seat).deck.cards()));
        let players = game.players.clone();

        let mut branched = game.clone();
        branched.renew_random(3);
        assert!(branched.is_sealed(), "renewing the random keeps the record");
        assert_eq!(
            [Seat::First, Seat::Second]
                .map(|seat| sorted_cards(branched.player(seat).deck.cards())),
            cards,
            "renewing the random does not change the deck's cards"
        );
        assert_eq!(
            branched.players, players,
            "the visible board does not change"
        );

        branched.step(&db, Action::Play { hand: 0 }).expect("play");
        assert!(
            damaged(&branched).is_some(),
            "the spell still hits a follower"
        );
    }

    #[test]
    fn the_new_seed_is_not_part_of_the_board_hash() {
        let db = spell_db(Effect::Seq(Vec::new()), None);
        let game = setup(&db, 5);
        let mut branched = game.clone();
        branched.renew_random(6);
        assert_eq!(
            branched.players, game.players,
            "the visible board does not change"
        );
        // ハッシュは盤面だけを映す。乱数の状態は記録から作り直せないので入れない。
        assert_eq!(game.state_hash(), branched.state_hash());
        // 探索の転置表は、乱数の出目が違う盤面を別に扱う。
        assert_ne!(
            game.state_hash_with_internals(),
            branched.state_hash_with_internals(),
            "the search hash keeps the random state"
        );
    }

    #[test]
    fn the_detaching_seed_drops_the_record() {
        let db = spell_db(Effect::Seq(Vec::new()), None);
        let mut game = setup(&db, 5);
        assert!(game.is_sealed(), "the game starts sealed");
        game.detach_with_seed(6);
        assert!(!game.is_sealed(), "the record is dropped");
        assert!(game.trace().is_none());
    }

    #[test]
    fn a_branched_game_can_be_played_on() {
        let db = spell_db(Effect::Seq(Vec::new()), None);
        let mut game = setup(&db, 7);
        game.renew_random(11);
        assert!(
            game.step(&db, Action::Play { hand: 0 }).is_ok(),
            "the spell is still playable"
        );
    }

    #[test]
    fn renewing_the_random_clears_the_given_values() {
        let db = spell_db(Effect::Draw(1.into()), None);
        let mut game = setup(&db, 1);
        // 次のドローに「山札が尽きた」値を与える。消えていなければ、このドローがそれを使おうとして指し手が失敗する。
        game.give_values(vec![RandomValue::DeckOut {
            seat: Seat::First,
            bottom: cardsim_core::DeckBottom::Victory,
        }]);
        game.renew_random(3);
        game.step(&db, Action::Play { hand: 0 })
            .expect("the given value is cleared, so the draw uses the random");
        assert!(
            !game.is_over(),
            "the given deck-out is not drawn after the random is renewed"
        );
        assert_eq!(game.phase, Phase::Main(Seat::First));
    }

    #[test]
    fn renewing_the_random_at_the_start_board_keeps_the_opening_hand() {
        // マリガンの前（開始時の盤面）でも乱数を替えられる。手札とデッキはそのまま。
        let db = spell_db(Effect::Seq(Vec::new()), None);
        let mut game = Game::new(&db, [deck(1, 20), deck(2, 20)], 2).expect("valid decks");
        let hands = [Seat::First, Seat::Second].map(|seat| {
            game.player(seat)
                .hand
                .iter()
                .map(|h| h.card().raw())
                .collect::<Vec<_>>()
        });
        game.renew_random(12);
        assert_eq!(
            [Seat::First, Seat::Second].map(|seat| {
                game.player(seat)
                    .hand
                    .iter()
                    .map(|h| h.card().raw())
                    .collect::<Vec<_>>()
            }),
            hands
        );
    }
}
