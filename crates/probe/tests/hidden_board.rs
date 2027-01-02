//! 中身を抜いた盤面と、同じ個体にランダムなカードを詰めた盤面を突き合わせる。
//!
//! 突き合わせには `--example fuzz --hidden` と共通の `cardsim_probe::hidden` を使う。

mod common;

use std::collections::BTreeMap;

use cardsim_probe::hidden::{HiddenCounts, compare_game};

#[expect(
    clippy::print_stdout,
    reason = "the stop rates are read from the test output"
)]
fn report(counts: &BTreeMap<&'static str, HiddenCounts>) {
    for (kind, c) in counts {
        let total = c.passed + c.stopped;
        println!(
            "{kind}: {} of {total} stopped ({:.1}%)",
            c.stopped,
            f64::from(c.stopped) * 100.0 / f64::from(total)
        );
    }
}

#[test]
fn an_action_that_passes_on_a_hidden_board_matches_the_board_with_the_hidden_cards_filled_in() {
    let db = common::card_db();
    let mut counts: BTreeMap<&'static str, HiddenCounts> = BTreeMap::new();
    for seed in 0..24 {
        let summary =
            compare_game(&db, seed, 3).unwrap_or_else(|failure| panic!("seed {seed}: {failure}"));
        for (kind, c) in summary.counts {
            let total = counts.entry(kind).or_default();
            total.passed += c.passed;
            total.stopped += c.stopped;
        }
    }
    report(&counts);
    // 手が停止した場合は比較しないため、通った手が十分にあることを確かめる。
    for kind in ["play", "attack", "end-turn"] {
        assert!(
            counts.get(kind).is_some_and(|c| c.passed > 100),
            "too few {kind} actions were compared"
        );
    }
}

/// 中身の無い札があっても通る手と、参照して止まる手を実際のカードで確かめる。
mod stops {
    use cardsim_core::{
        Action, CardId, Crest, Game, HiddenGame, InstanceId, Pick, RandomValue, ReserveCard, Seat,
        StepError, Target, ValuesFailure,
    };

    use cardsim_kamo::{UnseenValue, ValueRow};

    use super::common;

    /// (card:10021110)。【疾走】を持つ1/1。
    const QUICKBLADER: u32 = 10021110;
    /// (card:10001120)。進化すると山札から1枚引く。
    const LEAH: u32 = 10001120;
    /// (card:10101110)。手札1枚をデッキに戻して1枚引く。
    const RUBY: u32 = 10101110;
    /// (card:10904110)。デッキで働く【直接召喚】を持つ。
    const ZERAEL: u32 = 10904110;
    /// 【スペルブースト時】にコストが下がるフォロワー。
    const SPELLBOOSTED: u32 = 10032120;
    /// (card:10973310)。デッキの重複を調べるスペル。
    const HAKUGA: u32 = 10973310;
    /// (card:10563210)。【アクト】で手札を戻して引く。
    const AMULET: u32 = 10563210;
    /// (card:10564122)。引いた札のコストを読む。
    const CREST: u32 = 10564122;
    /// (card:10303210)。重複したデッキ内カードを消滅させる。
    const SLATE: u32 = 10303210;
    /// (card:10971110)。デッキに重複が無いかで選ぶ数が変わる。
    const RUSTY: u32 = 10971110;

    /// 先攻のメインフェーズ。両者のPPは10で、進化できるターン数に達している。
    fn game() -> (cardsim_core::CardDb, Game) {
        let db = common::card_db();
        let deck = vec![CardId::new(QUICKBLADER); 40];
        let mut game = Game::new(&db, [deck.clone(), deck], 1).expect("a valid deck");
        for _ in 0..2 {
            game.step(&db, Action::Mulligan { swap: 0 })
                .expect("a mulligan");
        }
        for player in &mut game.players {
            player.max_pp = 10;
            player.pp = 10;
            player.turns_taken = 10;
        }
        (db, game)
    }

    fn set_hand(game: &mut Game, seat: Seat, cards: &[u32]) {
        let hand = cards
            .iter()
            .map(|&c| ReserveCard::new(game.alloc_id(), CardId::new(c)))
            .collect();
        game.players[seat.index()].hand = hand;
    }

    fn set_deck(game: &mut Game, seat: Seat, cards: &[u32]) {
        let deck: Vec<ReserveCard> = cards
            .iter()
            .map(|&c| ReserveCard::new(game.alloc_id(), CardId::new(c)))
            .collect();
        game.players[seat.index()].deck = deck.into();
    }

    fn deck_of(game: &Game, seat: Seat) -> Vec<InstanceId> {
        game.players[seat.index()]
            .deck
            .iter()
            .map(|c| c.id)
            .collect()
    }

    /// 乱数の値が足りなければ候補の先頭を追加してやり直す。
    fn step(
        db: &cardsim_core::CardDb,
        game: &mut HiddenGame,
        action: Action,
    ) -> Result<(), (StepError, Option<ValuesFailure>)> {
        let mut values: Vec<RandomValue> = Vec::new();
        loop {
            let (answers, result) = game.step_with_values(db, action, values.clone());
            match (result, answers.into_failure()) {
                (Err(StepError::Stopped), Some(ValuesFailure::Exhausted(request))) => {
                    values.push(request.candidates[0].clone());
                }
                (result, failure) => return result.map_err(|error| (error, failure)),
            }
        }
    }

    fn pass(db: &cardsim_core::CardDb, game: &mut HiddenGame, action: Action) {
        step(db, game, action).unwrap_or_else(|e| panic!("{action:?} stopped: {e:?}"));
    }

    fn stops(db: &cardsim_core::CardDb, game: &mut HiddenGame, action: Action) {
        let before = game.state_hash();
        let turn = game.turn();
        let error = step(db, game, action).expect_err("the action stops");
        assert!(
            matches!(error, (StepError::Unseen { .. }, None)),
            "{error:?}"
        );
        assert_eq!(
            game.state_hash(),
            before,
            "a stopped action changes nothing"
        );
        assert_eq!(game.turn(), turn);
    }

    fn seen_hand(game: &HiddenGame, seat: Seat) -> Vec<Option<u32>> {
        game.hand(seat)
            .map(|(_, seen)| seen.map(|(card, _)| card.raw()))
            .collect()
    }

    fn hidden_hand_and_deck(
        game: &Game,
        seat: Seat,
        positions: &[usize],
        with_deck: bool,
    ) -> HiddenGame {
        let mut ids: Vec<InstanceId> = positions
            .iter()
            .map(|&i| game.players[seat.index()].hand[i].id)
            .collect();
        if with_deck {
            ids.extend(deck_of(game, seat));
        }
        game.hide(&ids).expect("a whole deck and hand cards")
    }

    #[test]
    fn an_unseen_card_in_the_hand_does_not_stop_play_evolve_draw_attack_or_end_turn() {
        let (db, mut game) = game();
        set_hand(&mut game, Seat::First, &[LEAH, QUICKBLADER, QUICKBLADER]);
        let mut hidden = hidden_hand_and_deck(&game, Seat::First, &[2], true);
        pass(&db, &mut hidden, Action::Play { hand: 0 });
        pass(&db, &mut hidden, Action::Play { hand: 0 });
        pass(
            &db,
            &mut hidden,
            Action::Attack {
                attacker: 1,
                target: Target::Leader,
            },
        );
        pass(&db, &mut hidden, Action::Evolve { unit: 0 });
        assert_eq!(
            seen_hand(&hidden, Seat::First),
            [None, None],
            "the evolve draw adds an unseen card"
        );
        pass(&db, &mut hidden, Action::EndTurn);
    }

    #[test]
    fn a_deck_checking_spell_in_the_hand_does_not_block_an_unrelated_attack() {
        let (db, mut game) = game();
        set_hand(&mut game, Seat::First, &[QUICKBLADER]);
        game.step(&db, Action::Play { hand: 0 }).expect("a unit");
        game.step(&db, Action::EndTurn).expect("end turn");
        set_hand(&mut game, Seat::Second, &[QUICKBLADER]);
        game.step(&db, Action::Play { hand: 0 })
            .expect("an enemy unit");
        game.step(&db, Action::EndTurn).expect("end turn");
        set_hand(&mut game, Seat::First, &[HAKUGA]);
        let mut hidden = hidden_hand_and_deck(&game, Seat::First, &[], true);
        let attack = Action::Attack {
            attacker: 0,
            target: Target::Leader,
        };
        let (legal, dropped) = hidden.legal_actions_with_dropped(&db);
        assert!(legal.contains(&attack));
        assert!(
            !legal.contains(&Action::Play { hand: 0 }),
            "the spell asks the deck"
        );
        assert!(dropped);
        pass(&db, &mut hidden, attack);
    }

    #[test]
    fn returning_a_direct_summon_card_to_an_unseen_deck_stops_but_others_pass() {
        let (db, mut game) = game();
        set_hand(
            &mut game,
            Seat::First,
            &[RUBY, ZERAEL, QUICKBLADER, SPELLBOOSTED],
        );
        let mut hidden = hidden_hand_and_deck(&game, Seat::First, &[], true);
        pass(&db, &mut hidden, Action::Play { hand: 0 });
        stops(&db, &mut hidden.clone(), Action::Choose(Pick::Hand(0)));
        pass(&db, &mut hidden.clone(), Action::Choose(Pick::Hand(1)));
        pass(&db, &mut hidden, Action::Choose(Pick::Hand(2)));
    }

    #[test]
    fn seen_and_unseen_cards_returned_together_to_an_empty_deck_do_not_mix() {
        let (db, mut game) = game();
        set_hand(&mut game, Seat::First, &[AMULET]);
        game.step(&db, Action::Play { hand: 0 })
            .expect("the amulet enters");
        set_hand(&mut game, Seat::First, &[QUICKBLADER, LEAH]);
        set_deck(&mut game, Seat::First, &[]);
        let mut hidden = hidden_hand_and_deck(&game, Seat::First, &[1], false);
        pass(&db, &mut hidden, Action::Engage { unit: 0 });
        assert_eq!(
            seen_hand(&hidden, Seat::First),
            [None, None],
            "the whole deck was hidden before the draws"
        );
    }

    #[test]
    fn a_drawn_card_cost_ability_stops_at_an_unseen_draw() {
        let (db, mut game) = game();
        set_deck(&mut game, Seat::Second, &[QUICKBLADER; 5]);
        let plain = hidden_hand_and_deck(&game, Seat::Second, &[], true);
        let id = game.alloc_id();
        game.players[Seat::Second.index()]
            .leader_area
            .crests
            .push(Crest {
                id,
                card: CardId::new(CREST),
                countdown: None,
                once_used: false,
                options_used: 0,
                seq_step: 0,
            });
        let mut hidden = hidden_hand_and_deck(&game, Seat::Second, &[], true);
        let value = RandomValue::UnseenDeckCard { seat: Seat::Second };
        let (answers, asked) = hidden.step_with_values(&db, Action::EndTurn, Vec::new());
        assert!(matches!(
            (asked, answers.failure()),
            (Err(StepError::Stopped), Some(ValuesFailure::Exhausted(_)))
        ));
        let turn = hidden.turn();
        let before = hidden.state_hash();
        assert_eq!(
            hidden
                .step_with_values(&db, Action::EndTurn, vec![value.clone()])
                .1,
            Err(StepError::Unseen { turn: turn + 1 })
        );
        assert_eq!(hidden.state_hash(), before);
        let mut plain = plain;
        plain
            .step_with_values(&db, Action::EndTurn, vec![value])
            .1
            .expect("no ability asks about the drawn card");
    }

    #[test]
    fn a_value_of_an_unseen_card_cannot_be_written_to_a_record() {
        for value in [
            RandomValue::UnseenDeckCard { seat: Seat::First },
            RandomValue::UnseenHandCard {
                seat: Seat::Second,
                position: 0,
            },
        ] {
            assert_eq!(ValueRow::from_random(value, false), Err(UnseenValue));
        }
    }

    #[test]
    fn deck_duplicate_conditions_stop_instead_of_failing_to_match() {
        let (db, mut game) = game();
        set_hand(&mut game, Seat::First, &[SLATE, RUSTY]);
        let mut hidden = hidden_hand_and_deck(&game, Seat::First, &[], true);
        stops(&db, &mut hidden, Action::Play { hand: 0 });
        stops(&db, &mut hidden, Action::Play { hand: 1 });
    }
}
