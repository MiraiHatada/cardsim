//! 進め直しで作る候補の振る舞い。

use cardsim_belief::{
    ApproxKind, Candidate, CountRanges, GenerateError, Generator, Hypothesis, KnownList,
    PlayerKnowledge,
};
use cardsim_core::{
    Action, CardDb, CardId, EnterSource, Event, Game, HandOrigin, InstanceId, Pick, RandomValue,
    Seat, Trace,
};

mod common;
use common::{
    ADD_TOKEN_SPELL, ADDED_TOKEN, BANISH_CHEAP_DECK_SPELL, BLANK_SPELL, BOOST_SPELL,
    BOUNCE_ENEMY_SPELL, BOUNCE_SPELL, CHEAP, CHOOSE_TRANSFORM_FOLLOWER, COPY_DECK_SPELL,
    COPY_HAND_SPELL, COST_VALUE_DRAW_SPELL, COSTLY, CRYSTAL_AMULET, CRYSTAL_FOLLOWER,
    DISCOUNT_FOLLOWER, DOUBLE_FUSE_SPELL, DOUBLE_TRANSFORM_SPELL, DRAW_SPELL,
    DYNAMIC_TRANSFORM_SPELL, FREE_DRAW_SPELL, GROWN_TOKEN, HEAVY, KIND_TRANSFORM_SPELL,
    RANDOM_PICK_SPELL, STUDIED_TOKEN, STUDY_SPELL, TAKE_SPELL, TWO_COPIES_SPELL,
    TWO_HAND_TO_DECK_SPELL, choose_hand, choose_hand_with, db, draw_values, end_turn,
    end_turn_with, hand_index, next_draw_value, play, play_with, walked, world,
};

/// 先攻が指し、後攻が見る盤面。
fn first_turn(db: &CardDb, hand: &[u32], deck: &[u32], seed: u64) -> Game {
    world(db, hand, deck, &[], &[1; 6], seed)
}

fn observed(game: &Game) -> PlayerKnowledge {
    PlayerKnowledge::observe(game, Seat::Second).expect("knowledge")
}

fn list(cards: &[u32]) -> KnownList {
    KnownList::new(cards.iter().map(|&card| CardId::new(card)).collect())
}

/// 候補どうしの比較に使う盤面のハッシュと、隠れた値を埋めた記録。
fn shape(candidate: &Candidate) -> (u64, Vec<Event>) {
    (
        candidate.game.state_hash(),
        candidate.hypothesis.completed.events().cloned().collect(),
    )
}

/// 手札で変身するまでのスペルブーストの回数。
fn boosts_before_transform(trace: &Trace) -> Option<usize> {
    let mut boosts = 0;
    for event in trace.events() {
        match event {
            Event::HandGroupQueued {
                origin: HandOrigin::Spellboosted,
                ..
            } => boosts += 1,
            Event::Private { event, .. } if matches!(**event, Event::Transform { .. }) => {
                return Some(boosts);
            }
            _ => {}
        }
    }
    None
}

#[test]
fn a_card_of_the_initial_hand_that_transformed_after_five_boosts_is_rebuilt() {
    let db = db();
    let mut hand = vec![STUDY_SPELL];
    hand.extend([DRAW_SPELL; 5]);
    let deck = [1, 2, 3, 4, 5, 6];
    let mut game = first_turn(&db, &hand, &deck, 1);
    for _ in 0..5 {
        play(&mut game, &db, Seat::First, DRAW_SPELL);
    }
    play(&mut game, &db, Seat::First, STUDIED_TOKEN);
    let truth = Hypothesis::from_truth(&game, Seat::Second).expect("sealed");
    assert_eq!(boosts_before_transform(&truth.completed), Some(5));
    let prior = KnownList::new(truth.opponent_deck.clone());
    for candidate in walked(&db, &observed(&game), &prior) {
        assert_eq!(
            boosts_before_transform(&candidate.hypothesis.completed),
            Some(5)
        );
    }
}

/// 観測者の知識は同じで隠れた値の違う2つの対局から、同じ候補ができる。
fn assert_indistinct(db: &CardDb, first: &Game, second: &Game, prior: &CountRanges) {
    let truth = |game: &Game| -> Vec<Event> {
        Hypothesis::from_truth(game, Seat::Second)
            .expect("sealed")
            .completed
            .events()
            .cloned()
            .collect()
    };
    assert_ne!(truth(first), truth(second), "the hidden values differ");
    let (a, b) = (observed(first), observed(second));
    assert_eq!(a.events(), b.events(), "the observer sees the same");
    let (a, b) = (walked(db, &a, prior), walked(db, &b, prior));
    for (seed, (a, b)) in a.iter().zip(&b).enumerate() {
        assert_eq!(shape(a), shape(b), "seed {seed}");
    }
}

fn ranges(cards: &[(u32, usize, usize)], size: usize) -> CountRanges {
    CountRanges::new(
        cards
            .iter()
            .map(|&(card, lo, hi)| (CardId::new(card), lo, hi)),
        size,
    )
    .expect("a prior")
}

#[test]
fn games_that_differ_in_the_number_of_hidden_transforms_give_the_same_candidates() {
    let db = db();
    let game = |deck: &[u32]| {
        let mut game = first_turn(&db, &[KIND_TRANSFORM_SPELL], deck, 1);
        play(&mut game, &db, Seat::First, KIND_TRANSFORM_SPELL);
        game
    };
    let prior = ranges(&[(KIND_TRANSFORM_SPELL, 1, 1), (1, 0, 4), (2, 0, 4)], 5);
    assert_indistinct(&db, &game(&[2, 2, 1, 1]), &game(&[2, 1, 1, 1]), &prior);
}

#[test]
fn games_that_differ_in_the_result_of_a_hidden_choice_give_the_same_candidates() {
    let db = db();
    let game = |seed: u64| {
        let mut game = first_turn(&db, &[RANDOM_PICK_SPELL, 1, 2, 3], &[1, 1], seed);
        play(&mut game, &db, Seat::First, RANDOM_PICK_SPELL);
        game
    };
    let first = game(1);
    let picked = |game: &Game| {
        Hypothesis::from_truth(game, Seat::Second)
            .expect("sealed")
            .completed
            .events()
            .find_map(|event| match event {
                Event::Pick { picked, .. } => Some(picked.truth.clone()),
                _ => None,
            })
            .expect("a pick")
    };
    let second = (2..64)
        .map(game)
        .find(|other| picked(other) != picked(&first))
        .expect("another seed picks another card");
    let prior = ranges(
        &[(RANDOM_PICK_SPELL, 1, 1), (1, 1, 3), (2, 1, 1), (3, 1, 1)],
        6,
    );
    assert_indistinct(&db, &first, &second, &prior);
}

#[test]
fn a_generator_that_has_served_other_seeds_answers_like_a_fresh_one() {
    let db = db();
    // コストが下がったカードは値下げ前に引いていたはずなので、進め直しを繰り返して値が合わない時期を覚える。
    let deck = [DISCOUNT_FOLLOWER, 1, 2, 3, 4, BLANK_SPELL];
    let mut game = first_turn(&db, &[FREE_DRAW_SPELL, BOOST_SPELL], &deck, 1);
    let values = next_draw_value(&game, Seat::First, DISCOUNT_FOLLOWER);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    play(&mut game, &db, Seat::First, BOOST_SPELL);
    play(&mut game, &db, Seat::First, DISCOUNT_FOLLOWER);
    let knowledge = observed(&game);
    let mut cards = vec![FREE_DRAW_SPELL, BOOST_SPELL];
    cards.extend(deck);
    let prior = list(&cards);
    let used = Generator::new(&db, &knowledge);
    let candidates: Vec<Candidate> = (0..64)
        .map(|seed| used.generate(&prior, seed).expect("candidate"))
        .collect();
    assert!(
        candidates.iter().any(|c| c.restarts > 0),
        "the board needs restarts"
    );
    for (seed, candidate) in (0u64..).zip(&candidates) {
        let fresh = Generator::new(&db, &knowledge)
            .generate(&prior, seed)
            .expect("candidate");
        let again = used.generate(&prior, seed).expect("candidate");
        assert_eq!(shape(candidate), shape(&fresh), "seed {seed}");
        assert_eq!(shape(&again), shape(&fresh), "seed {seed}");
    }
}

#[test]
fn a_hidden_card_turned_into_a_copy_of_the_observers_card_is_not_required_of_the_deck() {
    let db = db();
    // 後攻の手札の1枚が、観測者（先攻）のデッキにしか無いカードのコピーに変身する。
    let mut game = world(
        &db,
        &[BLANK_SPELL],
        &[COSTLY; 5],
        &[DYNAMIC_TRANSFORM_SPELL, 1],
        &[2, 3, 4],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, DYNAMIC_TRANSFORM_SPELL);
    choose_hand(&mut game, &db, 0);
    play(&mut game, &db, Seat::Second, COSTLY);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    walked(&db, &knowledge, &KnownList::new(truth.opponent_deck));
}

#[test]
fn a_hidden_copy_of_the_observers_board_card_is_not_required_of_the_deck() {
    let db = db();
    // 後攻が、観測者（先攻）の場のカードと同名のカードを手札に加えてプレイする。
    let mut game = world(&db, &[HEAVY], &[1; 5], &[TAKE_SPELL, 1], &[2, 3, 4], 1);
    play(&mut game, &db, Seat::First, HEAVY);
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, TAKE_SPELL);
    game.step(&db, Action::Choose(Pick::Enemy(0)))
        .expect("choose the board card");
    play(&mut game, &db, Seat::Second, HEAVY);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    walked(&db, &knowledge, &KnownList::new(truth.opponent_deck));
}

/// 後攻が先攻（観測者）の場の結晶をコピーしてプレイする。
fn take_the_crystal_and_play_it(game: &mut Game, db: &CardDb) {
    play(game, db, Seat::Second, TAKE_SPELL);
    game.step(db, Action::Choose(Pick::Enemy(0)))
        .expect("choose the crystal");
    // 手札に同名のカードがあっても、最後に加わった方をプレイする。
    let hand = game
        .player(Seat::Second)
        .hand
        .iter()
        .rposition(|c| c.card() == CardId::new(CRYSTAL_AMULET))
        .expect("the taken crystal");
    game.step(db, Action::Play { hand }).expect("play");
}

/// 観測者の場の結晶を相手がコピーしてプレイしても、結晶のカードを相手の初期デッキに数えない [rule:crystal.board-card]。
#[test]
fn a_hidden_copy_of_the_observers_crystal_is_not_required_of_the_deck() {
    let db = db();
    let mut game = world(
        &db,
        &[CRYSTAL_FOLLOWER],
        &[1; 5],
        &[TAKE_SPELL, 1],
        &[2, 3, 4],
        1,
    );
    game.players[Seat::First.index()].pp = 1;
    play(&mut game, &db, Seat::First, CRYSTAL_FOLLOWER);
    end_turn(&mut game, &db);
    take_the_crystal_and_play_it(&mut game, &db);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    walked(&db, &knowledge, &KnownList::new(truth.opponent_deck));
}

/// 観測者が相手の手札の結晶をコピーして場に出すと、相手はその結晶をコピーできる [rule:crystal.board-card]。
#[test]
fn a_crystal_the_observer_copied_may_be_copied_back() {
    let db = db();
    let mut game = world(
        &db,
        &[BOUNCE_ENEMY_SPELL, COPY_HAND_SPELL],
        &[1; 5],
        &[CRYSTAL_FOLLOWER, TAKE_SPELL],
        &[2, 3, 4],
        1,
    );
    end_turn(&mut game, &db);
    game.players[Seat::Second.index()].pp = 1;
    play(&mut game, &db, Seat::Second, CRYSTAL_FOLLOWER);
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::First, BOUNCE_ENEMY_SPELL);
    game.step(&db, Action::Choose(Pick::Enemy(0)))
        .expect("choose the crystal");
    let position = hand_index(&game, Seat::Second, CRYSTAL_AMULET) as u8;
    let values = vec![RandomValue::HandCard {
        seat: Seat::Second,
        position,
        card: CardId::new(CRYSTAL_AMULET),
    }];
    play_with(&mut game, &db, Seat::First, COPY_HAND_SPELL, values);
    play(&mut game, &db, Seat::First, CRYSTAL_AMULET);
    let values = next_draw_value(&game, Seat::Second, 2);
    end_turn_with(&mut game, &db, values);
    take_the_crystal_and_play_it(&mut game, &db);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    walked(&db, &knowledge, &KnownList::new(truth.opponent_deck));
}

#[test]
fn two_copy_effects_may_copy_the_same_card_twice() {
    let db = db();
    // 観測者（後攻）が、相手（先攻）の手札から、別々の2つの能力で同じ種類を2度コピーする。
    let mut game = world(&db, &[2, 3], &[1; 4], &[TWO_COPIES_SPELL], &[1; 6], 1);
    end_turn(&mut game, &db);
    let second = RandomValue::HandCard {
        seat: Seat::First,
        position: 0,
        card: CardId::new(2),
    };
    let values = vec![second.clone(), second];
    play_with(&mut game, &db, Seat::Second, TWO_COPIES_SPELL, values);
    let knowledge = observed(&game);
    let truth = Hypothesis::from_truth(&game, Seat::Second).expect("sealed");
    let originals = |trace: &Trace| -> Vec<Vec<InstanceId>> {
        trace
            .events()
            .filter_map(|event| match event {
                Event::Enter {
                    source: EnterSource::CopyOf { of, .. },
                    ..
                } => Some(of.truth.clone()),
                _ => None,
            })
            .collect()
    };
    let of = originals(&truth.completed);
    assert_eq!(of.len(), 2);
    assert_eq!(of[0], of[1], "the truth copies one card twice");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for candidate in walked(&db, &knowledge, &prior) {
        let of = originals(&candidate.hypothesis.completed);
        assert_eq!(of[0], of[1]);
    }
}

#[test]
fn a_draw_by_a_cost_formula_is_counted_as_approximate() {
    let db = db();
    let relaxed = |spell: u32| {
        let mut game = first_turn(&db, &[spell], &[1, 1, 2], 1);
        play(&mut game, &db, Seat::First, spell);
        let prior = list(&[spell, 1, 1, 2]);
        walked(&db, &observed(&game), &prior)
            .iter()
            .filter(|c| {
                c.approximations
                    .iter()
                    .any(|a| a.kind == ApproxKind::DrawRelaxed)
            })
            .count()
    };
    assert_eq!(relaxed(COST_VALUE_DRAW_SPELL), 64);
    assert_eq!(relaxed(FREE_DRAW_SPELL), 0);
}

#[test]
fn a_deck_that_lacks_a_seen_card_is_reported_without_running_to_the_limit() {
    let db = db();
    let mut game = first_turn(&db, &[1, 1], &[2, 2], 1);
    play(&mut game, &db, Seat::First, 1);
    play(&mut game, &db, Seat::First, 1);
    let knowledge = observed(&game);
    let generator = Generator::new(&db, &knowledge);
    // 2枚プレイした番号1が、デッキに1枚しか無い。
    assert_eq!(
        generator.generate(&list(&[1, 2, 2, 2]), 0).map(|_| ()),
        Err(GenerateError::PriorExhausted)
    );
    // 初期の手札とデッキの枚数に合わないリストには、どの経歴も無い。
    assert_eq!(
        generator.generate(&list(&[1, 1, 2, 2, 2]), 0).map(|_| ()),
        Err(GenerateError::NoHistory)
    );
}

#[test]
fn a_returned_card_of_a_kind_outside_the_deck_may_be_copied_from_the_hand() {
    let db = db();
    // 後攻が、手札に加えたトークンを場に出して手札に戻す。先攻はそれを手札からコピーする。
    let mut game = world(
        &db,
        &[COPY_HAND_SPELL],
        &[1; 5],
        &[ADD_TOKEN_SPELL, BOUNCE_SPELL],
        &[2, 3, 4],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, ADD_TOKEN_SPELL);
    play(&mut game, &db, Seat::Second, ADDED_TOKEN);
    play(&mut game, &db, Seat::Second, BOUNCE_SPELL);
    game.step(&db, Action::Choose(Pick::Ally(0)))
        .expect("choose the token");
    end_turn(&mut game, &db);
    let position = hand_index(&game, Seat::Second, ADDED_TOKEN) as u8;
    let values = vec![RandomValue::HandCard {
        seat: Seat::Second,
        position,
        card: CardId::new(ADDED_TOKEN),
    }];
    play_with(&mut game, &db, Seat::First, COPY_HAND_SPELL, values);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    walked(&db, &knowledge, &KnownList::new(truth.opponent_deck));
}

#[test]
fn a_kind_copied_from_the_deck_later_is_not_drawn_away_before_the_copy() {
    let db = db();
    // 先攻の山札は番号1・2・3。1枚引いた後、後攻が山札の番号1をコピーする。引いたのは番号1ではない。
    let mut game = world(
        &db,
        &[FREE_DRAW_SPELL],
        &[1, 2, 3],
        &[COPY_DECK_SPELL],
        &[1; 6],
        1,
    );
    let values = next_draw_value(&game, Seat::First, 2);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    let values = draw_values(Seat::Second, &[1], &[]);
    end_turn_with(&mut game, &db, values);
    let values = vec![RandomValue::DeckCard {
        seat: Seat::First,
        card: CardId::new(1),
        state: None,
    }];
    play_with(&mut game, &db, Seat::Second, COPY_DECK_SPELL, values);
    let knowledge = observed(&game);
    let drawn: std::collections::BTreeSet<u32> =
        walked(&db, &knowledge, &list(&[FREE_DRAW_SPELL, 1, 2, 3]))
            .iter()
            .flat_map(|c| {
                c.game
                    .player(Seat::First)
                    .hand
                    .iter()
                    .map(|c| c.card().raw())
                    .collect::<Vec<_>>()
            })
            .collect();
    assert_eq!(drawn, std::collections::BTreeSet::from([2, 3]));
}

#[test]
fn two_hidden_cards_that_leave_together_keep_the_one_that_is_played_later() {
    let db = db();
    // 先攻の手札の番号1・1・2のうち2枚が、見えずに山札に戻る。その後、引かずに番号1をプレイする。
    let hand = [TWO_HAND_TO_DECK_SPELL, 1, 1, 2];
    let deck = [3, 4];
    let mut game = first_turn(&db, &hand, &deck, 1);
    play(&mut game, &db, Seat::First, TWO_HAND_TO_DECK_SPELL);
    if !game
        .player(Seat::First)
        .hand
        .iter()
        .any(|c| c.card() == CardId::new(1))
    {
        panic!("the seed keeps one of the two cards");
    }
    play(&mut game, &db, Seat::First, 1);
    let knowledge = observed(&game);
    let generator = Generator::new(&db, &knowledge);
    let prior = list(&[TWO_HAND_TO_DECK_SPELL, 1, 1, 2, 3, 4]);
    let restarted = (0..300)
        .filter(|&seed| {
            generator
                .generate(&prior, seed)
                .expect("a history")
                .restarts
                > 0
        })
        .count();
    // 2枚の組を一様に選ぶと、3回に1回は番号1が2枚とも出てやり直しになる。
    assert!(restarted < 15, "{restarted} of 300 restarted");
}

#[test]
fn the_card_dealt_to_a_returned_position_is_weighted_by_what_can_still_happen() {
    let db = db();
    // 6種の山札から4枚配り、先頭の2枚を引き直して、手番に1枚引く。その後、番号1を使う。
    let deck = [1, 2, 3, 4, 5, 6];
    let ids: Vec<CardId> = deck.iter().map(|&c| CardId::new(c)).collect();
    let mut game = (0..200)
        .find_map(|seed| {
            let mut game =
                Game::new(&db, [ids.clone(), vec![CardId::new(1); 10]], seed).expect("setup");
            game.step(&db, Action::Mulligan { swap: 0b11 })
                .expect("swap");
            game.step(&db, Action::Mulligan { swap: 0 }).expect("keep");
            game.player(Seat::First)
                .hand
                .iter()
                .any(|c| c.card() == CardId::new(1))
                .then_some(game)
        })
        .expect("a seed with the card in hand");
    play(&mut game, &db, Seat::First, 1);
    let knowledge = observed(&game);
    let generator = Generator::new(&db, &knowledge);
    let prior = list(&deck);
    let seeds = 3000;
    let dealt_first = (0..seeds)
        .filter(|&seed| {
            let candidate = generator.generate(&prior, seed).expect("a history");
            let events: Vec<&Event> = candidate.hypothesis.completed.events().collect();
            let first = events
                .iter()
                .find_map(|event| match event {
                    Event::Enter {
                        seat: Seat::First,
                        source: EnterSource::Drawn { .. },
                        cards,
                        ..
                    } => Some(cards.truth[0]),
                    _ => None,
                })
                .expect("the opening draw");
            events.iter().any(|event| {
                matches!(event, Event::Leave { cards, kinds, .. }
                    if cards.truth == [first] && kinds.truth == [CardId::new(1)])
            })
        })
        .count();
    // 番号1が先頭に配られ（1/6）、戻した後に手番の始めに引かれる（1/2）確率は1/12。
    // 番号1を使えるのは5/6なので、その中では1/10。
    let ratio = dealt_first as f64 / seeds as f64;
    assert!((0.07..0.13).contains(&ratio), "{ratio}");
}

#[test]
fn the_individuals_of_a_candidate_have_ids_of_their_own() {
    let db = db();
    let ids = vec![CardId::new(CRYSTAL_AMULET); 10];
    let mut game = Game::new(&db, [ids.clone(), ids], 1).expect("setup");
    game.step(&db, Action::Mulligan { swap: 0 }).expect("keep");
    game.step(&db, Action::Mulligan { swap: 0 }).expect("keep");
    // アミュレットは場に出ても起点グループが積まれないので、場の札のIDはどの出来事も名指さない。
    play(&mut game, &db, Seat::First, CRYSTAL_AMULET);
    for candidate in walked(&db, &observed(&game), &list(&[CRYSTAL_AMULET; 10])) {
        assert_eq!(candidate.game.check_instance_ids(), Ok(()));
    }
}

#[test]
fn origins_that_leave_a_card_without_a_source_are_not_walked() {
    let db = db();
    // 先攻は番号1と2を1枚ずつ引き、後攻の手札の番号2をコピーして、番号1を1回、番号2を2回プレイする。
    // 番号2のうち1枚はコピーでしか手に入らない。番号1にコピーの枠を使うと、番号2が1枚足りなくなる。
    let hand = [FREE_DRAW_SPELL, FREE_DRAW_SPELL, COPY_HAND_SPELL];
    let deck = [1, 2];
    let mut game = world(&db, &hand, &deck, &[2], &[1; 6], 1);
    let values = next_draw_value(&game, Seat::First, 1);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    let values = next_draw_value(&game, Seat::First, 2);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    let values = vec![RandomValue::HandCard {
        seat: Seat::Second,
        position: 0,
        card: CardId::new(2),
    }];
    play_with(&mut game, &db, Seat::First, COPY_HAND_SPELL, values);
    for card in [1, 2, 2] {
        play(&mut game, &db, Seat::First, card);
    }
    let prior = list(&[FREE_DRAW_SPELL, FREE_DRAW_SPELL, COPY_HAND_SPELL, 1, 2]);
    for (seed, candidate) in walked(&db, &observed(&game), &prior).iter().enumerate() {
        assert_eq!(candidate.restarts, 0, "seed {seed}");
    }
}

#[test]
fn a_hidden_choice_does_not_transform_a_card_used_later() {
    let db = db();
    // 手札のフォロワーは、公開で加えた1枚と引いた1枚。後で公開の札を使うので、変身したのは引いた方。
    // 選択と変身の間に手札の能力に関する出来事が入る。
    let hand = [ADD_TOKEN_SPELL, FREE_DRAW_SPELL, CHOOSE_TRANSFORM_FOLLOWER];
    let mut game = world(&db, &hand, &[1], &[], &[1; 6], 1);
    play(&mut game, &db, Seat::First, ADD_TOKEN_SPELL);
    play(&mut game, &db, Seat::First, FREE_DRAW_SPELL);
    play(&mut game, &db, Seat::First, CHOOSE_TRANSFORM_FOLLOWER);
    let drawn = hand_index(&game, Seat::First, 1);
    choose_hand(&mut game, &db, drawn);
    play(&mut game, &db, Seat::First, GROWN_TOKEN);
    play(&mut game, &db, Seat::First, ADDED_TOKEN);
    let prior = list(&[
        ADD_TOKEN_SPELL,
        FREE_DRAW_SPELL,
        CHOOSE_TRANSFORM_FOLLOWER,
        1,
    ]);
    for (seed, candidate) in walked(&db, &observed(&game), &prior).iter().enumerate() {
        assert_eq!(candidate.restarts, 0, "seed {seed}");
    }
}

#[test]
fn a_card_used_later_is_not_one_of_the_materials_chosen_together() {
    let db = db();
    // 素材2枚を続けて選んだ後で両方が消滅する。1枚目に公開の札を選ぶと、後で使えない。
    let hand = [
        ADD_TOKEN_SPELL,
        FREE_DRAW_SPELL,
        FREE_DRAW_SPELL,
        DOUBLE_FUSE_SPELL,
    ];
    let mut game = world(&db, &hand, &[1, 2, 3], &[], &[1; 6], 1);
    play(&mut game, &db, Seat::First, ADD_TOKEN_SPELL);
    for card in [1, 2] {
        let values = next_draw_value(&game, Seat::First, card);
        play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    }
    let fused = hand_index(&game, Seat::First, DOUBLE_FUSE_SPELL);
    game.step(&db, Action::Fuse { hand: fused }).expect("fuse");
    let material = hand_index(&game, Seat::First, 1);
    choose_hand(&mut game, &db, material);
    let material = hand_index(&game, Seat::First, 2);
    let values = next_draw_value(&game, Seat::First, 3);
    choose_hand_with(&mut game, &db, material, values);
    play(&mut game, &db, Seat::First, ADDED_TOKEN);
    let prior = list(&[
        ADD_TOKEN_SPELL,
        FREE_DRAW_SPELL,
        FREE_DRAW_SPELL,
        DOUBLE_FUSE_SPELL,
        1,
        2,
        3,
    ]);
    for (seed, candidate) in walked(&db, &observed(&game), &prior).iter().enumerate() {
        assert_eq!(candidate.restarts, 0, "seed {seed}");
    }
}

#[test]
fn a_second_card_to_transform_is_chosen_knowing_the_first_is_gone() {
    let db = db();
    // 手札は `3` が2枚と `4` が1枚。2枚を変身させた後で `3` を使うので、`3` を2枚とも選んではいけない。
    let mut game = world(
        &db,
        &[DOUBLE_TRANSFORM_SPELL, 3, 3, 4],
        &[],
        &[],
        &[1; 6],
        1,
    );
    play(&mut game, &db, Seat::First, DOUBLE_TRANSFORM_SPELL);
    for card in [3, 4] {
        let chosen = hand_index(&game, Seat::First, card);
        choose_hand(&mut game, &db, chosen);
    }
    play(&mut game, &db, Seat::First, 3);
    let prior = list(&[DOUBLE_TRANSFORM_SPELL, 3, 3, 4]);
    for (seed, candidate) in walked(&db, &observed(&game), &prior).iter().enumerate() {
        assert_eq!(candidate.restarts, 0, "seed {seed}");
    }
}

#[test]
fn a_card_used_after_a_fusion_takes_the_rest_of_the_hand_is_drawn_after_it() {
    let db = db();
    // 【融合】で手札の残り2枚が非公開のまま消滅し、1枚引く。後で使う `1` が初期手札にあれば、素材になって消滅してしまう。
    let mut game = world(&db, &[DOUBLE_FUSE_SPELL, 3, 4], &[1, 5], &[], &[1; 6], 1);
    let fused = hand_index(&game, Seat::First, DOUBLE_FUSE_SPELL);
    game.step(&db, Action::Fuse { hand: fused }).expect("fuse");
    let material = hand_index(&game, Seat::First, 3);
    choose_hand(&mut game, &db, material);
    let material = hand_index(&game, Seat::First, 4);
    let values = next_draw_value(&game, Seat::First, 1);
    choose_hand_with(&mut game, &db, material, values);
    play(&mut game, &db, Seat::First, 1);
    let prior = list(&[DOUBLE_FUSE_SPELL, 1, 3, 4, 5]);
    for (seed, candidate) in walked(&db, &observed(&game), &prior).iter().enumerate() {
        assert_eq!(candidate.restarts, 0, "seed {seed}");
    }
}

#[test]
fn a_card_that_burns_later_has_not_left_the_observer_s_deck_before() {
    let db = db();
    // 観測者の山札から安い `1` が非公開で消滅し、残った `HEAVY` が次の引きで燃える。先に消滅したのは `1` しかない。
    let hand = [
        BANISH_CHEAP_DECK_SPELL,
        common::FILL_SPELL,
        common::BURN_FOLLOWER_SPELL,
    ];
    let mut game = first_turn(&db, &hand, &[HEAVY, 1], 1);
    for spell in hand {
        play(&mut game, &db, Seat::First, spell);
    }
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    for (seed, candidate) in walked(&db, &knowledge, &list(&[1; 6])).iter().enumerate() {
        assert_eq!(candidate.restarts, 0, "seed {seed}");
    }
}

#[test]
fn a_card_the_observer_draws_later_has_not_left_the_deck_unseen_before() {
    let db = db();
    // 後攻が自分の山札の安いカードを消滅させ、次の手番で残った高いカードを引く。
    // 消滅した個体は見えないが、後で引く個体が消滅しなかったことは分かる。
    let mut game = world(
        &db,
        &[BLANK_SPELL],
        &[1; 4],
        &[BANISH_CHEAP_DECK_SPELL],
        &[CHEAP, CHEAP, CHEAP, COSTLY],
        1,
    );
    let values = next_draw_value(&game, Seat::Second, CHEAP);
    end_turn_with(&mut game, &db, values);
    play(&mut game, &db, Seat::Second, BANISH_CHEAP_DECK_SPELL);
    let values = next_draw_value(&game, Seat::First, 1);
    end_turn_with(&mut game, &db, values);
    let values = next_draw_value(&game, Seat::Second, COSTLY);
    end_turn_with(&mut game, &db, values);
    let drawn = &game.player(Seat::Second).hand;
    assert!(
        drawn.iter().any(|c| c.card() == CardId::new(COSTLY)),
        "the observer draws the card that stayed"
    );
    let knowledge = observed(&game);
    let generator = Generator::new(&db, &knowledge);
    let prior = list(&[BLANK_SPELL, 1, 1, 1, 1]);
    for seed in 0..64 {
        let candidate = generator.generate(&prior, seed).expect("a history");
        assert_eq!(candidate.restarts, 0, "seed {seed}");
    }
}
