//! 最大コストで引いた記録を使う候補生成と検査 [rule:deck.draw-highest-cost]。

use std::collections::BTreeSet;

use cardsim_belief::{
    ApproxKind, Candidate, CheckKind, CountRanges, DeckPrior, Hypothesis, KnowledgeEvent,
    KnowledgeSource, KnownList, PlayerKnowledge, UncheckedKind, check, generate,
};
use cardsim_core::{CardId, DrawMethod, EnterSource, Event, Game, InstanceId, Latent, Seat};

mod common;
use common::{
    CHEAP, COST_VALUE_DRAW_SPELL, COST_VALUE_HIGHEST_DRAW_SPELL, COSTLY, DECK_SET_SPELL, ENHANCED,
    FREE_DRAW_SPELL, HEAVY, HIGHEST_DRAW_SPELL, db, next_draw_is, play, world,
};

/// 先攻の最初のターン。先攻の手札を `hand`、デッキを `deck` にし、ターン開始時のドローは行わない。
fn first_turn(hand: &[u32], deck: &[u32]) -> Game {
    let db = db();
    world(&db, hand, deck, &[], &[1; 6], 1)
}
fn observed(game: &Game) -> PlayerKnowledge {
    PlayerKnowledge::observe(game, Seat::Second).expect("knowledge")
}

fn list(cards: &[u32]) -> KnownList {
    KnownList::new(cards.iter().map(|&card| CardId::new(card)).collect())
}

/// シードごとに候補を作り、観測者の知識と矛盾しないことを確かめる。
fn candidates(knowledge: &PlayerKnowledge, prior: &dyn DeckPrior) -> Vec<Candidate> {
    let db = db();
    (0..20)
        .map(|seed| {
            let candidate = generate(&db, knowledge, prior, seed).expect("candidate");
            let report = check(&db, knowledge, &candidate.hypothesis);
            assert!(report.passed(), "seed {seed}: {report:?}");
            candidate
        })
        .collect()
}

/// 候補の先攻の手札をカードIDの昇順で返す。
fn hand(candidate: &Candidate) -> Vec<u32> {
    let mut cards: Vec<u32> = candidate
        .game
        .player(Seat::First)
        .hand
        .iter()
        .map(|card| card.card().raw())
        .collect();
    cards.sort_unstable();
    cards
}

#[test]
fn the_observer_sees_how_the_card_was_drawn() {
    let db = db();
    let mut game = first_turn(&[HIGHEST_DRAW_SPELL], &[COSTLY, 1, 1]);
    play(&mut game, &db, Seat::First, HIGHEST_DRAW_SPELL);
    assert!(
        observed(&game).events().iter().any(|event| matches!(
            event,
            KnowledgeEvent::Enter {
                source: KnowledgeSource::Drawn {
                    method: DrawMethod::HighestCost(_),
                },
                ..
            }
        )),
        "the method is public"
    );
}

#[test]
fn every_candidate_draws_a_card_of_the_highest_cost_and_any_tie_is_possible() {
    let db = db();
    // コスト5は2枚で、残りはコスト4以下。
    let deck = [1, 2, CHEAP, HEAVY, COSTLY, ENHANCED];
    let mut game = first_turn(&[HIGHEST_DRAW_SPELL], &deck);
    play(&mut game, &db, Seat::First, HIGHEST_DRAW_SPELL);
    let prior = list(&[HIGHEST_DRAW_SPELL, 1, 2, CHEAP, HEAVY, COSTLY, ENHANCED]);
    let mut drawn = BTreeSet::new();
    for candidate in candidates(&observed(&game), &prior) {
        let hand = hand(&candidate);
        assert!(hand == [ENHANCED] || hand == [COSTLY], "{hand:?}");
        drawn.insert(hand[0]);
    }
    assert_eq!(drawn.len(), 2, "both ties are possible");
}

#[test]
fn the_draws_take_the_costs_in_order_until_the_next_highest_is_left() {
    let db = db();
    let mut game = first_turn(
        &[HIGHEST_DRAW_SPELL, HIGHEST_DRAW_SPELL],
        &[1, 2, HEAVY, COSTLY],
    );
    play(&mut game, &db, Seat::First, HIGHEST_DRAW_SPELL);
    play(&mut game, &db, Seat::First, HIGHEST_DRAW_SPELL);
    let prior = list(&[HIGHEST_DRAW_SPELL, HIGHEST_DRAW_SPELL, 1, 2, HEAVY, COSTLY]);
    for candidate in candidates(&observed(&game), &prior) {
        assert_eq!(hand(&candidate), [HEAVY, COSTLY]);
    }
}

/// 最大コストで引いたカードが後でプレイされたとき、そのカードより高い適合カードをデッキに残す候補は作らない。
#[test]
fn no_candidate_keeps_a_card_above_the_one_that_was_drawn_and_then_played() {
    let db = db();
    let mut game = first_turn(&[HIGHEST_DRAW_SPELL], &[1, 2, 3, HEAVY]);
    play(&mut game, &db, Seat::First, HIGHEST_DRAW_SPELL);
    play(&mut game, &db, Seat::First, HEAVY);
    // 事前分布から作るデッキに `COSTLY` があると、最大コストの引きで `HEAVY` は引けない。
    let prior = CountRanges::new(
        [
            (HIGHEST_DRAW_SPELL, 1, 1),
            (1, 0, 2),
            (2, 0, 2),
            (3, 0, 2),
            (HEAVY, 1, 1),
            (COSTLY, 0, 1),
        ]
        .map(|(card, lo, hi)| (CardId::new(card), lo, hi)),
        5,
    )
    .expect("a prior");
    for candidate in candidates(&observed(&game), &prior) {
        assert!(
            !candidate
                .hypothesis
                .opponent_deck
                .contains(&CardId::new(COSTLY)),
            "{:?}",
            candidate.hypothesis.opponent_deck
        );
    }
}

#[test]
fn the_current_cost_in_the_deck_is_compared() {
    let db = db();
    let mut game = first_turn(
        &[DECK_SET_SPELL, HIGHEST_DRAW_SPELL],
        &[1, 2, HEAVY, COSTLY],
    );
    play(&mut game, &db, Seat::First, DECK_SET_SPELL);
    play(&mut game, &db, Seat::First, HIGHEST_DRAW_SPELL);
    let prior = list(&[DECK_SET_SPELL, HIGHEST_DRAW_SPELL, 1, 2, HEAVY, COSTLY]);
    for candidate in candidates(&observed(&game), &prior) {
        assert_eq!(hand(&candidate), [HEAVY]);
    }
}

/// 絞りなしのドローと最大コストのドローの後で、コストが低いカードをプレイする。
/// より高いカードを先に引き切れないため、低いカードは絞りなしのドローに割り当てる。
#[test]
fn a_cheap_card_revealed_later_is_not_left_for_a_highest_cost_draw() {
    let db = db();
    let mut game = first_turn(
        &[FREE_DRAW_SPELL, HIGHEST_DRAW_SPELL],
        &[1, CHEAP, COSTLY, ENHANCED],
    );
    // 絞りなしのドローで `CHEAP`、最大コストのドローで `COSTLY` を引く。
    next_draw_is(&mut game, Seat::First, CHEAP);
    play(&mut game, &db, Seat::First, FREE_DRAW_SPELL);
    next_draw_is(&mut game, Seat::First, COSTLY);
    play(&mut game, &db, Seat::First, HIGHEST_DRAW_SPELL);
    play(&mut game, &db, Seat::First, CHEAP);
    let prior = list(&[
        FREE_DRAW_SPELL,
        HIGHEST_DRAW_SPELL,
        1,
        CHEAP,
        COSTLY,
        ENHANCED,
    ]);
    for candidate in candidates(&observed(&game), &prior) {
        assert!(
            !candidate
                .approximations
                .iter()
                .any(|a| a.kind == ApproxKind::Retried),
            "{:?}",
            candidate.approximations
        );
    }
}

/// 引いた個体を `id` に差し替えた仮説。
fn draw_instead(hypothesis: &Hypothesis, id: InstanceId) -> Hypothesis {
    let mut completed = cardsim_core::Trace::new();
    for event in hypothesis.completed.events() {
        let mut event = event.clone();
        if let Event::Enter {
            source:
                EnterSource::Drawn {
                    method: DrawMethod::HighestCost(_),
                },
            cards,
            ..
        } = &mut event
        {
            *cards = Latent::new(vec![id], cards.known_to);
        }
        completed.push(event);
    }
    Hypothesis {
        opponent_deck: hypothesis.opponent_deck.clone(),
        completed,
    }
}

/// 先攻のデッキにあるカード `card` の個体ID。
fn deck_id(game: &Game, card: u32) -> InstanceId {
    game.player(Seat::First)
        .deck
        .iter()
        .find(|c| c.card() == CardId::new(card))
        .expect("the card is in the deck")
        .id
}

#[test]
fn a_hypothesis_that_drew_a_card_below_the_highest_cost_fails_the_check() {
    let db = db();
    let mut game = first_turn(&[HIGHEST_DRAW_SPELL], &[1, CHEAP, COSTLY]);
    let cheap = deck_id(&game, CHEAP);
    play(&mut game, &db, Seat::First, HIGHEST_DRAW_SPELL);
    let knowledge = observed(&game);
    let truth = Hypothesis::from_truth(&game, Seat::Second).expect("sealed");
    assert!(check(&db, &knowledge, &truth).passed());
    let report = check(&db, &knowledge, &draw_instead(&truth, cheap));
    // 引いた個体を差し替えると、その個体を引いたときの起点の記録とも食い違う。
    assert!(
        report
            .failures
            .iter()
            .any(|f| f.kind == CheckKind::NotHighestCost),
        "{report:?}"
    );
}

#[test]
fn the_check_compares_the_current_cost_in_the_deck() {
    let db = db();
    let mut game = first_turn(&[DECK_SET_SPELL, HIGHEST_DRAW_SPELL], &[1, HEAVY, COSTLY]);
    let costly = deck_id(&game, COSTLY);
    play(&mut game, &db, Seat::First, DECK_SET_SPELL);
    play(&mut game, &db, Seat::First, HIGHEST_DRAW_SPELL);
    let knowledge = observed(&game);
    let truth = Hypothesis::from_truth(&game, Seat::Second).expect("sealed");
    // 印刷されたコストが最大の `COSTLY` はコスト1になっていて、`HEAVY` が最大。
    assert!(check(&db, &knowledge, &truth).passed());
    assert!(
        check(&db, &knowledge, &draw_instead(&truth, costly))
            .failures
            .iter()
            .any(|f| f.kind == CheckKind::NotHighestCost)
    );
}

#[test]
fn a_draw_filtered_by_a_cost_value_is_reported_as_unchecked() {
    let db = db();
    for (spell, unchecked) in [
        (COST_VALUE_DRAW_SPELL, true),
        (COST_VALUE_HIGHEST_DRAW_SPELL, true),
        (HIGHEST_DRAW_SPELL, false),
    ] {
        let mut game = first_turn(&[spell], &[1, 1, 1]);
        play(&mut game, &db, Seat::First, spell);
        let truth = Hypothesis::from_truth(&game, Seat::Second).expect("sealed");
        let report = check(&db, &observed(&game), &truth);
        assert!(report.passed(), "{report:?}");
        assert_eq!(
            report
                .unchecked
                .iter()
                .any(|u| u.kind == UncheckedKind::DrawContext),
            unchecked,
            "spell {spell}: {report:?}"
        );
    }
}
