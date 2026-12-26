//! 手札の上限で燃えた引きについての知識・候補の生成・検査 [rule:zones.hand-limit]。

use std::collections::BTreeSet;

use cardsim_belief::{
    ApproxKind, Candidate, CheckKind, Hypothesis, KnowledgeEvent, KnownList, PlayerKnowledge,
    Reveal, UncheckedKind, check, generate,
};
use cardsim_core::{
    Action, CardId, DrawMethod, Event, Game, InstanceId, Latent, Pick, Seat, SeatSet, Trace,
};

mod common;
use common::{
    BIG, BLANK_SPELL, BURN_COST_VALUE_SPELL, BURN_FOLLOWER_SPELL, BURN_HIGHEST_SPELL, CHEAP,
    COSTLY, CROSS_ZONE_SPELL, DECK_SET_SPELL, DEDUPE_SPELL, DRAW_TWO_DISCOUNT_SPELL, ENHANCED,
    FILL_SPELL, FREE_DRAW_SPELL, HEAVY, HIGHEST_DRAW_SPELL, RAISE_BACK_SPELL, TWO_FOLLOWERS_SPELL,
    db, end_turn, give, next_draw_is, play, world,
};

/// 先攻の最初のターン。先攻の手札を `hand`、デッキを `deck` にし、ターン開始時のドローは行わない。
fn first_turn(hand: &[u32], deck: &[u32]) -> Game {
    world(&db(), hand, deck, &[], &[1; 6], 1)
}

fn observed(game: &Game, seat: Seat) -> PlayerKnowledge {
    PlayerKnowledge::observe(game, seat).expect("knowledge")
}

fn list(cards: &[u32]) -> KnownList {
    KnownList::new(cards.iter().map(|&card| CardId::new(card)).collect())
}

/// シードごとに候補を作り、観測者の知識と矛盾しないことを確かめる。
fn candidates(knowledge: &PlayerKnowledge, prior: &KnownList) -> Vec<Candidate> {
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

/// 仮説で燃えたカードの種類を燃えた順に返す。
fn burned_kinds(candidate: &Candidate) -> Vec<u32> {
    candidate
        .hypothesis
        .completed
        .events()
        .filter_map(|event| match event {
            Event::Burned { kind, .. } => Some(kind.truth.raw()),
            _ => None,
        })
        .collect()
}

fn assert_not_retried(candidate: &Candidate) {
    assert!(
        !candidate
            .approximations
            .iter()
            .any(|a| a.kind == ApproxKind::Retried),
        "{:?}",
        candidate.approximations
    );
}

/// `seat` のデッキにあるカード `card` の個体ID。
fn deck_id(game: &Game, seat: Seat, card: u32) -> InstanceId {
    game.player(seat)
        .deck
        .iter()
        .find(|c| c.card() == CardId::new(card))
        .expect("the card is in the deck")
        .id
}

/// 燃えた個体を、カード `card` の個体 `id` に差し替えた仮説。
fn burn_instead(hypothesis: &Hypothesis, id: InstanceId, card: u32) -> Hypothesis {
    let mut completed = Trace::new();
    for event in hypothesis.completed.events() {
        let mut event = event.clone();
        if let Event::Burned {
            card: burned, kind, ..
        } = &mut event
        {
            *burned = Latent::new(id, burned.known_to);
            *kind = Latent::new(CardId::new(card), kind.known_to);
        }
        completed.push(event);
    }
    Hypothesis {
        opponent_deck: hypothesis.opponent_deck.clone(),
        completed,
    }
}

fn has_failure(game: &Game, hypothesis: &Hypothesis, kind: CheckKind) -> bool {
    let db = db();
    check(&db, &observed(game, Seat::Second), hypothesis)
        .failures
        .iter()
        .any(|failure| failure.kind == kind)
}

/// 後攻の初期手札は `spell` と何もしないスペル7枚。ターン開始時に3番のカードを引いて手札が9枚になった盤面を返す。
fn second_hand_near_the_limit(spell: u32) -> Game {
    let db = db();
    let mut hand = vec![spell];
    hand.extend([BLANK_SPELL; 7]);
    let mut game = world(&db, &[], &[1; 6], &hand, &[1, 2, 3], 1);
    next_draw_is(&mut game, Seat::Second, 3);
    end_turn(&mut game, &db);
    game
}

/// 同じ効果で引いた2枚目が燃えても、手札に入った1枚目は「それ」の推測に含める [rule:referent.same-sentence]。
#[test]
fn a_card_drawn_before_a_burned_draw_is_still_named_by_the_group() {
    let db = db();
    let mut game = second_hand_near_the_limit(DRAW_TWO_DISCOUNT_SPELL);
    give(&mut game, Seat::Second, &[1, 2], &[]);
    play(&mut game, &db, Seat::Second, DRAW_TWO_DISCOUNT_SPELL);
    // コストが下がった1枚目をプレイすると、払ったPPが公開される。
    play(&mut game, &db, Seat::Second, 1);
    let knowledge = observed(&game, Seat::First);
    let prior = list(&[
        DRAW_TWO_DISCOUNT_SPELL,
        BLANK_SPELL,
        BLANK_SPELL,
        BLANK_SPELL,
        BLANK_SPELL,
        BLANK_SPELL,
        BLANK_SPELL,
        BLANK_SPELL,
        1,
        2,
        3,
    ]);
    candidates(&knowledge, &prior);
}

/// 引き方は両者に見え、個体はどちらにも見えず、種類は持ち主だけに見える。
#[test]
fn a_burned_draw_shows_the_method_to_both_and_the_kind_to_the_owner_only() {
    let db = db();
    let mut game = first_turn(&[FILL_SPELL, BURN_FOLLOWER_SPELL], &[2]);
    play(&mut game, &db, Seat::First, FILL_SPELL);
    play(&mut game, &db, Seat::First, BURN_FOLLOWER_SPELL);
    let truth_events: Vec<_> = game.trace().expect("sealed").events().collect();
    assert!(
        truth_events.iter().any(|event| matches!(
            event,
            Event::Burned { card, kind, .. }
                if card.known_to == SeatSet::NONE && kind.known_to == SeatSet::of(Seat::First)
        )),
        "nobody knows the individual and the owner knows the kind"
    );
    for seat in [Seat::First, Seat::Second] {
        let knowledge = observed(&game, seat);
        let burned: Vec<_> = knowledge
            .events()
            .iter()
            .filter_map(|event| match event {
                KnowledgeEvent::Burned {
                    method, card, kind, ..
                } => Some((method, card, kind)),
                _ => None,
            })
            .collect();
        let [(method, card, kind)] = burned[..] else {
            panic!("{seat:?}: one card burned, got {burned:?}");
        };
        assert!(matches!(method, DrawMethod::Matching(_)), "{seat:?}");
        assert_eq!(card, &Reveal::Hidden, "{seat:?}");
        let expected = if seat == Seat::First {
            Reveal::Known(CardId::new(2))
        } else {
            Reveal::Hidden
        };
        assert_eq!(kind, &expected, "{seat:?}");
    }
}

#[test]
fn every_candidate_burns_a_card_that_matches_the_draw() {
    let db = db();
    let deck = [BLANK_SPELL, BLANK_SPELL, 2, 3];
    let mut game = first_turn(&[FILL_SPELL, BURN_FOLLOWER_SPELL], &deck);
    play(&mut game, &db, Seat::First, FILL_SPELL);
    play(&mut game, &db, Seat::First, BURN_FOLLOWER_SPELL);
    let prior = list(&[
        FILL_SPELL,
        BURN_FOLLOWER_SPELL,
        BLANK_SPELL,
        BLANK_SPELL,
        2,
        3,
    ]);
    let mut burned = BTreeSet::new();
    for candidate in candidates(&observed(&game, Seat::Second), &prior) {
        let kinds = burned_kinds(&candidate);
        assert!(kinds == [2] || kinds == [3], "{kinds:?}");
        burned.insert(kinds[0]);
    }
    assert_eq!(burned.len(), 2, "both followers can burn");
}

/// 手札の空きが1枚のときにフォロワーを2枚引く。手札に入る1枚目も燃える2枚目もフォロワー。
#[test]
fn both_the_drawn_and_the_burned_card_of_one_effect_match() {
    let db = db();
    let deck = [BLANK_SPELL, BLANK_SPELL, BLANK_SPELL, 2, 3];
    let mut game = first_turn(&[FILL_SPELL, TWO_FOLLOWERS_SPELL], &deck);
    play(&mut game, &db, Seat::First, FILL_SPELL);
    play(&mut game, &db, Seat::First, TWO_FOLLOWERS_SPELL);
    let prior = list(&[
        FILL_SPELL,
        TWO_FOLLOWERS_SPELL,
        BLANK_SPELL,
        BLANK_SPELL,
        BLANK_SPELL,
        2,
        3,
    ]);
    for candidate in candidates(&observed(&game, Seat::Second), &prior) {
        let burned = burned_kinds(&candidate);
        let drawn: Vec<u32> = candidate
            .game
            .player(Seat::First)
            .hand
            .iter()
            .map(|card| card.card().raw())
            .filter(|card| [2, 3].contains(card))
            .collect();
        assert!(
            (burned == [2] && drawn == [3]) || (burned == [3] && drawn == [2]),
            "drawn {drawn:?}, burned {burned:?}"
        );
        assert!(
            candidate
                .game
                .player(Seat::First)
                .deck
                .iter()
                .all(|card| card.card() == CardId::new(BLANK_SPELL))
        );
    }
}

#[test]
fn every_candidate_burns_a_card_of_the_highest_cost() {
    let db = db();
    // コスト5は2枚で、残りはコスト4以下。
    let deck = [1, CHEAP, HEAVY, COSTLY, ENHANCED];
    let mut game = first_turn(&[FILL_SPELL, BURN_HIGHEST_SPELL], &deck);
    play(&mut game, &db, Seat::First, FILL_SPELL);
    play(&mut game, &db, Seat::First, BURN_HIGHEST_SPELL);
    let prior = list(&[
        FILL_SPELL,
        BURN_HIGHEST_SPELL,
        1,
        CHEAP,
        HEAVY,
        COSTLY,
        ENHANCED,
    ]);
    let mut burned = BTreeSet::new();
    for candidate in candidates(&observed(&game, Seat::Second), &prior) {
        let kinds = burned_kinds(&candidate);
        assert!(kinds == [ENHANCED] || kinds == [COSTLY], "{kinds:?}");
        burned.insert(kinds[0]);
    }
    assert_eq!(burned.len(), 2, "both ties are possible");
}

#[test]
fn a_burned_highest_draw_compares_the_current_cost_in_the_deck() {
    let db = db();
    let mut game = first_turn(
        &[DECK_SET_SPELL, FILL_SPELL, BURN_HIGHEST_SPELL],
        &[1, HEAVY, COSTLY],
    );
    play(&mut game, &db, Seat::First, DECK_SET_SPELL);
    play(&mut game, &db, Seat::First, FILL_SPELL);
    play(&mut game, &db, Seat::First, BURN_HIGHEST_SPELL);
    let prior = list(&[
        DECK_SET_SPELL,
        FILL_SPELL,
        BURN_HIGHEST_SPELL,
        1,
        HEAVY,
        COSTLY,
    ]);
    for candidate in candidates(&observed(&game, Seat::Second), &prior) {
        assert_eq!(burned_kinds(&candidate), [HEAVY]);
    }
}

/// 最大コストのフォロワーを3回引く。高コストの2枚が燃えた後、3枚目の低コストのフォロワーをプレイする。
/// 低コストのフォロワーは3回目に引けるので、最初の条件なしのドローには後で公開されるスペルを割り当てられる。
#[test]
fn a_cheap_card_drawn_after_higher_cards_burned_needs_no_retry() {
    let db = db();
    let mut game = first_turn(
        &[
            FILL_SPELL,
            FREE_DRAW_SPELL,
            BURN_HIGHEST_SPELL,
            BURN_HIGHEST_SPELL,
            HIGHEST_DRAW_SPELL,
        ],
        &[BLANK_SPELL, CHEAP, COSTLY, ENHANCED],
    );
    play(&mut game, &db, Seat::First, FILL_SPELL);
    next_draw_is(&mut game, Seat::First, BLANK_SPELL);
    play(&mut game, &db, Seat::First, FREE_DRAW_SPELL);
    next_draw_is(&mut game, Seat::First, COSTLY);
    play(&mut game, &db, Seat::First, BURN_HIGHEST_SPELL);
    next_draw_is(&mut game, Seat::First, ENHANCED);
    play(&mut game, &db, Seat::First, BURN_HIGHEST_SPELL);
    next_draw_is(&mut game, Seat::First, CHEAP);
    play(&mut game, &db, Seat::First, HIGHEST_DRAW_SPELL);
    play(&mut game, &db, Seat::First, CHEAP);
    play(&mut game, &db, Seat::First, BLANK_SPELL);
    let prior = list(&[
        FILL_SPELL,
        FREE_DRAW_SPELL,
        BURN_HIGHEST_SPELL,
        BURN_HIGHEST_SPELL,
        HIGHEST_DRAW_SPELL,
        BLANK_SPELL,
        CHEAP,
        COSTLY,
        ENHANCED,
    ]);
    for candidate in candidates(&observed(&game, Seat::Second), &prior) {
        assert_not_retried(&candidate);
    }
}

/// 観測者は燃えたカードの種類を知る。同じ種類でもデッキでのコストが違えば、引き方に適合する個体が燃える。
#[test]
fn the_observers_own_burned_draw_takes_the_individual_that_matches_the_method() {
    let db = db();
    let mut game = first_turn(
        &[
            COSTLY,
            RAISE_BACK_SPELL,
            FILL_SPELL,
            BURN_HIGHEST_SPELL,
            BURN_HIGHEST_SPELL,
        ],
        &[COSTLY, 1],
    );
    play(&mut game, &db, Seat::First, RAISE_BACK_SPELL);
    game.step(&db, Action::Choose(Pick::Hand(0)))
        .expect("choose the card to return");
    play(&mut game, &db, Seat::First, FILL_SPELL);
    play(&mut game, &db, Seat::First, BURN_HIGHEST_SPELL);
    play(&mut game, &db, Seat::First, BURN_HIGHEST_SPELL);
    assert_eq!(game.player(Seat::First).deck.len(), 1);
    let knowledge = observed(&game, Seat::First);
    for candidate in candidates(&knowledge, &list(&[1; 6])) {
        assert_eq!(burned_kinds(&candidate), [COSTLY, COSTLY]);
        assert_not_retried(&candidate);
    }
}

/// デッキから非公開で消滅させるカードには、後で燃えて持ち主に種類が分かるカードを選ばない。
#[test]
fn a_hidden_banish_keeps_the_card_that_the_observer_burns_later() {
    let db = db();
    let mut game = first_turn(
        &[CROSS_ZONE_SPELL, FILL_SPELL, BURN_FOLLOWER_SPELL],
        &[BIG, 1, 1, 1],
    );
    play(&mut game, &db, Seat::First, CROSS_ZONE_SPELL);
    play(&mut game, &db, Seat::First, FILL_SPELL);
    play(&mut game, &db, Seat::First, BURN_FOLLOWER_SPELL);
    let knowledge = observed(&game, Seat::First);
    for candidate in candidates(&knowledge, &list(&[1; 6])) {
        assert_eq!(burned_kinds(&candidate), [BIG]);
        assert_not_retried(&candidate);
    }
}

/// 手札からデッキに戻した個体は記録に残っていても、この後は現れない。後で燃えるカードの代わりにこの個体を消滅させられる。
#[test]
fn a_hidden_banish_takes_a_returned_card_rather_than_the_card_burned_later() {
    let db = db();
    let mut game = first_turn(
        &[
            1,
            RAISE_BACK_SPELL,
            CROSS_ZONE_SPELL,
            FILL_SPELL,
            BURN_FOLLOWER_SPELL,
        ],
        &[BIG],
    );
    play(&mut game, &db, Seat::First, RAISE_BACK_SPELL);
    game.step(&db, Action::Choose(Pick::Hand(0)))
        .expect("choose the card to return");
    play(&mut game, &db, Seat::First, CROSS_ZONE_SPELL);
    play(&mut game, &db, Seat::First, FILL_SPELL);
    play(&mut game, &db, Seat::First, BURN_FOLLOWER_SPELL);
    let knowledge = observed(&game, Seat::First);
    for candidate in candidates(&knowledge, &list(&[1; 6])) {
        assert_eq!(burned_kinds(&candidate), [BIG]);
        assert_not_retried(&candidate);
    }
}

/// デッキにある同じ種類の2枚はコストが異なる。片方が非公開で消滅した後、最大コストのフォロワーを2回引いて燃やす。
/// どちらが消滅したかで燃える順が変わる。どちらの場合も、候補で燃えるのは持ち主が見た種類のフォロワーで、引く直前のコストが最大。
#[test]
fn a_hidden_banish_keeps_the_individuals_that_fit_the_later_burned_draws() {
    let db = db();
    let mut burned = BTreeSet::new();
    for seed in 1..=10 {
        let mut game = world(
            &db,
            &[
                COSTLY,
                DECK_SET_SPELL,
                RAISE_BACK_SPELL,
                DEDUPE_SPELL,
                FILL_SPELL,
                BURN_HIGHEST_SPELL,
                BURN_HIGHEST_SPELL,
            ],
            &[COSTLY, HEAVY],
            &[],
            &[1; 6],
            seed,
        );
        play(&mut game, &db, Seat::First, DECK_SET_SPELL);
        play(&mut game, &db, Seat::First, RAISE_BACK_SPELL);
        game.step(&db, Action::Choose(Pick::Hand(0)))
            .expect("choose the card to return");
        play(&mut game, &db, Seat::First, DEDUPE_SPELL);
        play(&mut game, &db, Seat::First, FILL_SPELL);
        play(&mut game, &db, Seat::First, BURN_HIGHEST_SPELL);
        play(&mut game, &db, Seat::First, BURN_HIGHEST_SPELL);
        let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
        let kinds: Vec<u32> = truth
            .completed
            .events()
            .filter_map(|event| match event {
                Event::Burned { kind, .. } => Some(kind.truth.raw()),
                _ => None,
            })
            .collect();
        burned.insert(kinds);
        candidates(&observed(&game, Seat::First), &list(&[1; 6]));
    }
    assert_eq!(
        burned,
        BTreeSet::from([vec![HEAVY, COSTLY], vec![COSTLY, HEAVY]])
    );
}

/// 燃えたカードの種類は持ち主が見たとおりに記録し、個体だけを別の種類のものに差し替える。
#[test]
fn a_hypothesis_whose_burned_individual_is_not_of_the_kind_the_owner_saw_fails_the_check() {
    let db = db();
    let mut game = first_turn(&[FILL_SPELL, BURN_FOLLOWER_SPELL], &[2, 3]);
    let other = deck_id(&game, Seat::First, 3);
    play(&mut game, &db, Seat::First, FILL_SPELL);
    next_draw_is(&mut game, Seat::First, 2);
    play(&mut game, &db, Seat::First, BURN_FOLLOWER_SPELL);
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let knowledge = observed(&game, Seat::First);
    assert!(check(&db, &knowledge, &truth).passed());
    let report = check(&db, &knowledge, &burn_instead(&truth, other, 2));
    assert!(
        report
            .failures
            .iter()
            .any(|failure| failure.kind == CheckKind::PublishedKind),
        "{report:?}"
    );
}

#[test]
fn a_hypothesis_that_burned_a_card_outside_the_filter_fails_the_check() {
    let db = db();
    let mut game = first_turn(&[FILL_SPELL, BURN_FOLLOWER_SPELL], &[BLANK_SPELL, 2]);
    let spell = deck_id(&game, Seat::First, BLANK_SPELL);
    play(&mut game, &db, Seat::First, FILL_SPELL);
    play(&mut game, &db, Seat::First, BURN_FOLLOWER_SPELL);
    let truth = Hypothesis::from_truth(&game, Seat::Second).expect("sealed");
    assert!(check(&db, &observed(&game, Seat::Second), &truth).passed());
    assert!(has_failure(
        &game,
        &burn_instead(&truth, spell, BLANK_SPELL),
        CheckKind::FilteredDraw
    ));
}

#[test]
fn a_hypothesis_that_burned_a_card_below_the_highest_cost_fails_the_check() {
    let db = db();
    let mut game = first_turn(&[FILL_SPELL, BURN_HIGHEST_SPELL], &[CHEAP, COSTLY]);
    let cheap = deck_id(&game, Seat::First, CHEAP);
    play(&mut game, &db, Seat::First, FILL_SPELL);
    play(&mut game, &db, Seat::First, BURN_HIGHEST_SPELL);
    let truth = Hypothesis::from_truth(&game, Seat::Second).expect("sealed");
    assert!(check(&db, &observed(&game, Seat::Second), &truth).passed());
    assert!(has_failure(
        &game,
        &burn_instead(&truth, cheap, CHEAP),
        CheckKind::NotHighestCost
    ));
}

#[test]
fn a_burned_draw_filtered_by_a_cost_value_is_reported_as_unchecked() {
    let db = db();
    let mut game = first_turn(&[FILL_SPELL, BURN_COST_VALUE_SPELL], &[1, 1]);
    play(&mut game, &db, Seat::First, FILL_SPELL);
    play(&mut game, &db, Seat::First, BURN_COST_VALUE_SPELL);
    for seat in [Seat::First, Seat::Second] {
        let truth = Hypothesis::from_truth(&game, seat).expect("sealed");
        let report = check(&db, &observed(&game, seat), &truth);
        assert!(report.passed(), "{seat:?}: {report:?}");
        assert!(
            report
                .unchecked
                .iter()
                .any(|u| u.kind == UncheckedKind::DrawContext),
            "{seat:?}: {report:?}"
        );
    }
}
