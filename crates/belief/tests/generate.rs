//! 知識だけから候補を作ること。

use std::cell::Cell;

use cardsim_belief::{
    ATTEMPT_LIMIT, ApproxKind, Candidate, CardCounts, CheckKind, CountRanges, DeckPrior,
    GenerateError, Generator, Hypothesis, KnowledgeEvent, KnownList, PlayerKnowledge, PublicBoard,
    Reveal, check, generate,
};
use cardsim_core::{
    Action, CardDb, CardFilter, CardId, ChoiceFilter, Event, Game, InstanceId, Keywords, Latent,
    LeaveTo, Narrow, Phase, Pick, ReserveMutation, ReserveZone, Rng, Seat, SeatSet, Selector,
    Trace,
};

mod common;
use common::{
    ACTIVATION_OPTION_SPELL, ADD_FUSE_SPELL, ADD_TOKEN_SPELL, ADD_TWO_SPELL, ADDED_TOKEN,
    BANISH_HAND_SPELL, BIG, BLANK_SPELL, BOOST_SPELL, CHEAP, CHEAP_DRAW_SPELL,
    CHOOSE_BUFF_FOLLOWER, CHOOSE_BUFF_SPELL, CHOOSE_TRANSFORM_FOLLOWER, CLUE_AMULET,
    COPY_DECK_SPELL, COPY_HAND_SPELL, COST_FUSE_SPELL, COSTLY, CROSS_ZONE_SPELL, CRYSTAL_AMULET,
    CRYSTAL_FOLLOWER, DECK_DOWN_SPELL, DECK_UP_SPELL, DESTROY_SPELL, DISCARD_ALL_CLUES_SPELL,
    DISCARD_CHOICE_SPELL, DISCARD_CLUE_SPELL, DISCARD_EXCEPT_FAT_SPELL, DISCOUNT_FOLLOWER,
    DOUBLE_FUSE_SPELL, DOUBLE_OPTION_SPELL, DRAW_AND_PUT_SPELL, DRAW_OPTION_SPELL, DRAW_SPELL,
    DYNAMIC_TRANSFORM_SPELL, END_OPTION_AMULET, FAT, FREE_DRAW_SPELL, FUSE_SPELL, FUSED_TOKEN,
    FUSING_AMULET, GROWING_SPELL, GROWN_TOKEN, HAND_GRANT_SPELL, HAND_OTHER_GRANT_SPELL,
    HAND_TO_DECK_SPELL, HEAVY, KIND_TRANSFORM_SPELL, LOUD_SPELL, PICK_SPELL, PRIVATE_OPTION_SPELL,
    PROOF_CHEAP_FOLLOWER, PROOF_FOLLOWER, PUT_HAND_SPELL, RANDOM_DISCARD_SPELL, RANDOM_PICK_SPELL,
    REPLACE_DECK_SPELL, RETURN_OPTION_SPELL, TWO_DRAWS_SPELL, TWO_OPTION_SPELL,
    ZONE_TRANSFORM_SPELL, choose_hand, choose_hand_with, db, deal, draw_values, end_turn,
    end_turn_with, fuse, hand_index, next_draw_value, play, play_with, walked_within_limit, world,
};

/// 先攻の観測者が見る後攻のデッキの初期リスト（手札を含む）に合う事前分布。
fn prior_for(total: usize) -> CountRanges {
    CountRanges::new(
        (1..=6)
            .chain([PICK_SPELL, RANDOM_PICK_SPELL])
            .map(|c| (CardId::new(c), 0, total)),
        total,
    )
    .expect("a prior")
}

#[test]
fn the_same_knowledge_prior_and_seed_give_the_same_candidate() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[PICK_SPELL, 1, 2],
        &[3, 4, 5, 6, 1, 2],
        3,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, PICK_SPELL);
    choose_hand(&mut game, &db, 0);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let prior = KnownList::new(vec![
        CardId::new(PICK_SPELL),
        CardId::new(1),
        CardId::new(2),
        CardId::new(3),
        CardId::new(4),
        CardId::new(5),
        CardId::new(6),
        CardId::new(1),
        CardId::new(2),
    ]);
    let a = generate(&db, &knowledge, &prior, 7).expect("candidate");
    let b = generate(&db, &knowledge, &prior, 7).expect("candidate");
    assert_eq!(a.game, b.game);
    assert_eq!(a.hypothesis.opponent_deck, b.hypothesis.opponent_deck);
    assert_eq!(a.approximations, b.approximations);
}

#[test]
fn games_that_differ_only_in_secrets_give_the_same_candidates() {
    let db = db();
    // 後攻のデッキの並び・乱数の結果・手札から選んだ個体だけが違う。観測者の知識が等しいので、候補も等しい。
    let hand = [RANDOM_PICK_SPELL, 1, 2, 3];
    for (seed_a, seed_b) in [(1u64, 2u64), (5, 9), (11, 31)] {
        let mut a = world(&db, &[], &[1; 6], &hand, &[3, 4, 5, 6, 1, 2], seed_a);
        let mut b = world(&db, &[], &[1; 6], &hand, &[2, 1, 6, 5, 4, 3], seed_b);
        for game in [&mut a, &mut b] {
            end_turn(game, &db);
            play(game, &db, Seat::Second, RANDOM_PICK_SPELL);
        }
        let ka = PlayerKnowledge::observe(&a, Seat::First).expect("knowledge");
        let kb = PlayerKnowledge::observe(&b, Seat::First).expect("knowledge");
        assert_eq!(ka, kb);
        let prior = prior_for(10);
        let ca = generate(&db, &ka, &prior, 4).expect("candidate");
        let cb = generate(&db, &kb, &prior, 4).expect("candidate");
        assert_eq!(ca.game, cb.game);
        assert_eq!(ca.hypothesis.opponent_deck, cb.hypothesis.opponent_deck);
    }
}

/// 候補の盤面・仮説・近似が一致することを確かめる。
fn assert_same_candidate(label: &str, seed: u64, reused: &Candidate, fresh: &Candidate) {
    assert_eq!(reused.game, fresh.game, "{label}: seed {seed}: game");
    assert_eq!(
        reused.game.state_hash_with_internals(),
        fresh.game.state_hash_with_internals(),
        "{label}: seed {seed}: game internals"
    );
    assert_eq!(
        reused.hypothesis.opponent_deck, fresh.hypothesis.opponent_deck,
        "{label}: seed {seed}: opponent deck"
    );
    let events = |candidate: &Candidate| {
        candidate
            .hypothesis
            .completed
            .events()
            .map(|event| format!("{event:?}"))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        events(reused),
        events(fresh),
        "{label}: seed {seed}: completed events"
    );
    assert_eq!(
        reused.approximations, fresh.approximations,
        "{label}: seed {seed}: approximations"
    );
}

/// seed ごとに新しい `Generator` を使った結果と使い回した結果を比べる。
/// 一巡した後、同じ `Generator` に同じ seed を逆順で渡してもう一度比べる。
fn assert_reused_generator_matches_fresh(db: &CardDb, game: &Game, observer: Seat, label: &str) {
    let knowledge = PlayerKnowledge::observe(game, observer).expect("knowledge");
    let truth = Hypothesis::from_truth(game, observer).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck);
    let seeds = [0u64, 1, 7, 23];
    let fresh: Vec<Candidate> = seeds
        .iter()
        .map(|&seed| {
            Generator::new(db, &knowledge)
                .generate(&prior, seed)
                .expect("fresh candidate")
        })
        .collect();
    let generator = Generator::new(db, &knowledge);
    let forward: Vec<Candidate> = seeds
        .iter()
        .map(|&seed| generator.generate(&prior, seed).expect("reused candidate"))
        .collect();
    for ((&seed, reused), fresh) in seeds.iter().zip(&forward).zip(&fresh) {
        assert_same_candidate(label, seed, reused, fresh);
    }
    let reversed: Vec<u64> = seeds.iter().rev().copied().collect();
    let backward: Vec<Candidate> = reversed
        .iter()
        .map(|&seed| generator.generate(&prior, seed).expect("reused candidate"))
        .collect();
    for ((&seed, reused), fresh) in reversed.iter().zip(&backward).zip(fresh.iter().rev()) {
        assert_same_candidate(label, seed, reused, fresh);
    }
}

#[test]
fn a_reused_generator_matches_fresh_calls_when_a_hand_transform_is_planned() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[GROWING_SPELL, BOOST_SPELL, 1],
        &[2, 3, 4, 5, 6, 1],
        3,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, BOOST_SPELL);
    play(&mut game, &db, Seat::Second, GROWN_TOKEN);
    assert_reused_generator_matches_fresh(&db, &game, Seat::First, "hand transform");
}

#[test]
fn a_reused_generator_matches_fresh_calls_without_a_hand_transform() {
    let db = db();
    let game = world(
        &db,
        &[],
        &[1; 6],
        &[PICK_SPELL, 1, 2],
        &[3, 4, 5, 6, 1, 2],
        3,
    );
    assert_reused_generator_matches_fresh(&db, &game, Seat::First, "no hand transform");
}

#[test]
fn a_candidate_keeps_the_public_board_the_sizes_and_the_observer_hand() {
    let db = db();
    let mut game = world(
        &db,
        &[BLANK_SPELL, 1],
        &[2, 3, 4, 5],
        &[DRAW_SPELL, 1, 2],
        &[3, 4, 5, 6, 1],
        2,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, DRAW_SPELL);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    let candidate = generate(&db, &knowledge, &prior, 9).expect("candidate");
    let (board, own) = PublicBoard::from_game(&candidate.game, Seat::First);
    assert_eq!(&board, knowledge.board());
    assert_eq!(&own, knowledge.own());
    assert!(!candidate.game.is_sealed());
    // 候補の相手の手札は、相手のデッキのリストに含まれるカードで、知らない個体を持ち込まない。
    for card in &candidate.game.player(Seat::Second).hand {
        assert!(truth.opponent_deck.contains(&card.card()));
    }
}

#[test]
fn a_candidate_keeps_the_sigil_count_of_an_opponent_unit() {
    // 土の印の数は実機で見える公開の情報 [rule:sigil.enter]。
    let db = db();
    let mut game = world(&db, &[1], &[2, 3, 4], &[1, 2], &[3, 4, 5, 6], 4);
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, 1);
    assert_eq!(game.player(Seat::Second).board.len(), 1);
    game.players[Seat::Second.index()].board[0].sigils = 3;
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in [1, 2, 77] {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        assert_eq!(
            candidate.game.player(Seat::Second).board,
            game.player(Seat::Second).board,
            "seed {seed}"
        );
    }
}

// 後で公開される個体を隠れた引きに割り当てるときの絞りの適合は、デッキでの今のコストで判定する。
// 印刷のコストが5・2の `COSTLY`・`CHEAP` が、デッキでのコスト変更の後に2・5になる。
// 絞りなしの引きの次のコスト2以下の引きは `COSTLY` しか引けないので、`CHEAP`・`COSTLY` の順に引く。
// 印刷のコストで判定すると、絞りなしの引きで `COSTLY` を先に引き、次の絞りを緩める近似が出る。
// 観測者は後攻、引くのは先攻（盤面は先攻のメインから始まるので、ターン開始の引きが無い）。
#[test]
fn a_filtered_draw_is_assigned_by_the_cost_in_the_deck() {
    let db = db();
    let mut game = world(
        &db,
        &[
            DECK_DOWN_SPELL,
            DECK_UP_SPELL,
            FREE_DRAW_SPELL,
            CHEAP_DRAW_SPELL,
        ],
        &[COSTLY, HEAVY, HEAVY, HEAVY, CHEAP],
        &[1, 2, 3],
        &[1; 6],
        1,
    );
    for spell in [DECK_DOWN_SPELL, DECK_UP_SPELL] {
        play(&mut game, &db, Seat::First, spell);
    }
    let values = next_draw_value(&game, Seat::First, CHEAP);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    let values = next_draw_value(&game, Seat::First, COSTLY);
    play_with(&mut game, &db, Seat::First, CHEAP_DRAW_SPELL, values);
    // 引いたのは `CHEAP`（絞りなし）と `COSTLY`（絞り）。どちらも公開される。
    play(&mut game, &db, Seat::First, CHEAP);
    play(&mut game, &db, Seat::First, COSTLY);
    let knowledge = PlayerKnowledge::observe(&game, Seat::Second).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::Second).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 1..=20 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let kinds: Vec<_> = candidate.approximations.iter().map(|a| a.kind).collect();
        assert!(
            !kinds.contains(&ApproxKind::DrawRelaxed),
            "seed {seed}: {kinds:?}"
        );
    }
}
#[test]
fn a_prior_that_cannot_hold_the_seen_cards_is_exhausted() {
    let db = db();
    let mut game = world(&db, &[], &[1; 6], &[1, 2], &[3, 3, 3], 1);
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, 1);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    // 見えたカード1を含まないリスト。
    let prior = KnownList::new(vec![
        CardId::new(2),
        CardId::new(3),
        CardId::new(3),
        CardId::new(3),
        CardId::new(3),
    ]);
    assert_eq!(
        generate(&db, &knowledge, &prior, 1).map(|_| ()),
        Err(GenerateError::PriorExhausted)
    );
}

#[test]
fn the_true_list_candidates_pass_the_checker_on_a_small_board() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[PICK_SPELL, 1, 2],
        &[3, 4, 5, 6, 1, 2],
        3,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, PICK_SPELL);
    choose_hand(&mut game, &db, 0);
    play(&mut game, &db, Seat::Second, 1);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 0..20 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "seed {seed}: {report:?}");
    }
}

/// 後攻が捨てた札の種類。
fn discarded(hypothesis: &Hypothesis) -> Vec<CardId> {
    hypothesis
        .completed
        .events()
        .filter_map(|event| match event {
            Event::Leave {
                seat: Seat::Second,
                to: LeaveTo::Cemetery,
                kinds,
                ..
            } => Some(kinds.truth.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

// 手札の証拠を捨てると、どれを捨てたかは持ち主だけが知る [rule:discard.hidden]。
// 捨てる条件（証拠のアミュレット）は文面で公開なので、候補は証拠の個体を捨てたことにする。
// 手札に証拠が無い経歴では、代わりにほかの札を捨てず、進め直す。
// すべて捨てる形では、候補の手札の証拠をすべて捨てる。
#[test]
fn a_hidden_clue_discard_picks_clues_in_the_candidate() {
    let db = db();
    // すべて捨てる形では、デッキにも証拠を1枚置く。候補がそれを手札に置くと、手札の証拠が観測より多くなり、その候補は観測と食い違う。
    for (spell, hand, deck) in [
        (
            DISCARD_CLUE_SPELL,
            vec![DISCARD_CLUE_SPELL, CLUE_AMULET, 1, 2],
            vec![3, 4, 5, 6],
        ),
        (
            DISCARD_ALL_CLUES_SPELL,
            vec![DISCARD_ALL_CLUES_SPELL, CLUE_AMULET, CLUE_AMULET, 1],
            vec![3, 4, CLUE_AMULET, 6],
        ),
    ] {
        let mut game = world(&db, &[], &[1; 6], &hand, &deck, 1);
        end_turn(&mut game, &db);
        play(&mut game, &db, Seat::Second, spell);
        assert!(
            !game
                .player(Seat::Second)
                .hand
                .iter()
                .any(|h| h.card() == CardId::new(CLUE_AMULET)),
            "spell {spell}: every clue was discarded in the real game"
        );
        let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
        let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
        let prior = KnownList::new(truth.opponent_deck.clone());
        for seed in 0..20 {
            let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
            assert!(
                !candidate
                    .game
                    .player(Seat::Second)
                    .hand
                    .iter()
                    .any(|h| h.card() == CardId::new(CLUE_AMULET)),
                "spell {spell} seed {seed}: no clue is left in the candidate hand"
            );
            assert_eq!(
                discarded(&candidate.hypothesis),
                discarded(&truth),
                "spell {spell} seed {seed}: only clues are discarded"
            );
            let report = check(&db, &knowledge, &candidate.hypothesis);
            assert!(report.passed(), "spell {spell} seed {seed}: {report:?}");
        }
    }
}

// 手札の変身は持ち主にしか見えない。変身先のトークンはデッキに無いので、公開された個体を初期の個体に
// 当てると種類が食い違う。
#[test]
fn a_hidden_transform_published_later_passes_the_checker() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[GROWING_SPELL, BOOST_SPELL, 1],
        &[2, 3, 4, 5, 6, 1],
        3,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, BOOST_SPELL);
    play(&mut game, &db, Seat::Second, GROWN_TOKEN);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    assert!(
        !truth.opponent_deck.contains(&CardId::new(GROWN_TOKEN)),
        "the token is not in the deck"
    );
    for seed in 0..20 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "seed {seed}: {report:?}");
        assert_eq!(candidate.hypothesis.opponent_deck, truth.opponent_deck);
        // 後でプレイされたトークンは、手札で非公開のまま変身したカード。
        let events: Vec<&Event> = candidate.hypothesis.completed.events().collect();
        let played = events
            .iter()
            .find_map(|event| match event {
                Event::Leave {
                    to: LeaveTo::Played,
                    kinds,
                    cards,
                    ..
                } if kinds.truth.first() == Some(&CardId::new(GROWN_TOKEN)) => {
                    cards.truth.first().copied()
                }
                _ => None,
            })
            .expect("the token is played");
        assert!(
            events.iter().any(|event| matches!(
                event,
                Event::Private { event, .. }
                    if matches!(event.as_ref(), Event::Transform { ids, .. } if ids.truth.contains(&played))
            )),
            "seed {seed}"
        );
    }
}

// コピーしたカードは自分の手札で見えるので、その種類が相手のデッキにある。
#[test]
fn a_copy_of_an_enemy_deck_card_puts_its_kind_in_the_opponent_deck() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1, 2, 3, 4, 5, 6],
        &[COPY_DECK_SPELL],
        &[3, 3, 3],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, COPY_DECK_SPELL);
    let copy = game
        .player(Seat::Second)
        .hand
        .last()
        .expect("the copy is in the hand")
        .card();
    let knowledge = PlayerKnowledge::observe(&game, Seat::Second).expect("knowledge");
    for candidate in walked_within_limit(&db, &knowledge, &prior_for(6)) {
        assert!(
            candidate.hypothesis.opponent_deck.contains(&copy),
            "the copied kind is in the deck"
        );
    }
}

// 相手の手札の変身は、変身先が観測者に知られない。
// 後でプレイされて初めて変身先と個体が公開されるので、生成は後で公開される個体を変身の結果に当てておく。
#[test]
fn a_hidden_transform_result_is_bound_to_the_card_that_is_played_later() {
    let db = db();
    // 相手の初期の手札は1枚だけ。コピーと融合で、初期の手札より多くの個体が後で公開される。
    let mut game = world(
        &db,
        &[BLANK_SPELL],
        &[1, 2, 3],
        &[FUSING_AMULET],
        &[1, 2, 3, COPY_HAND_SPELL],
        1,
    );
    let values = next_draw_value(&game, Seat::Second, COPY_HAND_SPELL);
    end_turn_with(&mut game, &db, values);
    let values = vec![cardsim_core::RandomValue::HandCard {
        seat: Seat::First,
        position: 0,
        card: CardId::new(BLANK_SPELL),
    }];
    play_with(&mut game, &db, Seat::Second, COPY_HAND_SPELL, values);
    let copy = hand_index(&game, Seat::Second, BLANK_SPELL);
    game.step(&db, Action::Play { hand: copy })
        .expect("the copy is played");
    let values = next_draw_value(&game, Seat::First, 1);
    end_turn_with(&mut game, &db, values);
    let values = next_draw_value(&game, Seat::Second, 2);
    end_turn_with(&mut game, &db, values);
    let amulet = hand_index(&game, Seat::Second, FUSING_AMULET);
    fuse(&mut game, &db, amulet);
    let token = hand_index(&game, Seat::Second, FUSED_TOKEN);
    game.step(&db, Action::Play { hand: token })
        .expect("the transformed card is played");
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    // 相手の初期の手札は融合するアミュレット1枚。見えた `BLANK_SPELL` とコピーのスペルを含む、初期の個体と同じ枚数のデッキ。
    let prior = KnownList::new(
        [FUSING_AMULET, 1, 2, COPY_HAND_SPELL, BLANK_SPELL]
            .into_iter()
            .map(CardId::new)
            .collect(),
    );
    for seed in 0..20 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "seed {seed}: {report:?}");
        assert_eq!(
            candidate.game.player(Seat::Second).hand.len(),
            game.player(Seat::Second).hand.len(),
            "seed {seed}: the played card left the hand"
        );
    }
}

// 相手のデッキのカードの種類を選ぶ変身は、変身先も個体も観測者に知られない。
// 後でその個体がプレイされて初めて公開されるので、生成は後で公開される個体を変身の結果に当てておく。
#[test]
fn a_dynamic_hidden_transform_result_is_played_later() {
    let db = db();
    // 観測者（先攻）のデッキは `FAT` だけ。後攻の手札のカード1枚が、その `FAT` のコピーに変身する。
    let mut game = world(
        &db,
        &[BLANK_SPELL],
        &[FAT; 5],
        &[DYNAMIC_TRANSFORM_SPELL, 1],
        &[2, 3, 4],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, DYNAMIC_TRANSFORM_SPELL);
    choose_hand(&mut game, &db, 0);
    play(&mut game, &db, Seat::Second, FAT);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 0..20 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let kinds: Vec<_> = candidate.approximations.iter().map(|a| a.kind).collect();
        assert!(
            kinds.contains(&ApproxKind::Transform),
            "seed {seed}: {kinds:?}"
        );
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "seed {seed}: {report:?}");
    }
}

// 動的な見えない変身の後で、同じ種類のカードが隠れてコピーされ、そのコピーを後でプレイする。
// 変身の当て先は、その後の隠れたコピーより前なので、後で公開される個体に使わない。
#[test]
fn a_transform_plan_does_not_take_a_card_generated_later() {
    let db = db();
    let mut game = world(
        &db,
        &[BLANK_SPELL],
        &[FUSE_SPELL; 5],
        &[DYNAMIC_TRANSFORM_SPELL, COPY_DECK_SPELL, 1],
        &[3, 3, FUSE_SPELL],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, DYNAMIC_TRANSFORM_SPELL);
    let target = hand_index(&game, Seat::Second, 1);
    choose_hand(&mut game, &db, target);
    play(&mut game, &db, Seat::Second, COPY_DECK_SPELL);
    // コピーは手札の最後に加わる。変身したカードではなく、コピーをプレイする。
    let copy = game.player(Seat::Second).hand.len() - 1;
    game.step(&db, Action::Play { hand: copy })
        .expect("play the copy");
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    // この局面では、正しい条件なら1回目の試行で合う seed を使う。
    let seed = 0u64;
    let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
    let report = check(&db, &knowledge, &candidate.hypothesis);
    assert!(report.passed(), "seed {seed}: {report:?}");
}

// 非公開で変身、コピー、再度の変身が順に起こり、2回目の変身先が公開される。
// 2つの変身先とコピーは同じ種類で、観測者には出たカードがどれか区別できない。
#[test]
fn either_hidden_transform_can_make_the_card_played_later() {
    let db = db();
    let mut game = world(
        &db,
        &[BLANK_SPELL],
        &[FAT; 5],
        &[
            DYNAMIC_TRANSFORM_SPELL,
            COPY_DECK_SPELL,
            DYNAMIC_TRANSFORM_SPELL,
            1,
            2,
        ],
        &[3, FAT],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, DYNAMIC_TRANSFORM_SPELL);
    let first = hand_index(&game, Seat::Second, 1);
    choose_hand(&mut game, &db, first);
    play(&mut game, &db, Seat::Second, COPY_DECK_SPELL);
    play(&mut game, &db, Seat::Second, DYNAMIC_TRANSFORM_SPELL);
    // 2番目の変身の結果は、2があった位置に入る。その個体をプレイする。
    let result = hand_index(&game, Seat::Second, 2);
    choose_hand(&mut game, &db, result);
    game.step(&db, Action::Play { hand: result })
        .expect("play the second transform's result");
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    let mut used = [false; 2];
    // 1回目の変身でできた札を使う経歴はまれなので、シードを多めに試す。
    for seed in 0..400u64 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "seed {seed}: {report:?}");
        let play_id = candidate
            .hypothesis
            .completed
            .events()
            .find_map(|event| match event {
                Event::Leave {
                    to: LeaveTo::Played,
                    kinds,
                    cards,
                    ..
                } if kinds.truth.first() == Some(&CardId::new(FAT)) => cards.truth.first().copied(),
                _ => None,
            })
            .expect("the played FAT");
        let results: Vec<Vec<InstanceId>> = candidate
            .hypothesis
            .completed
            .events()
            .filter_map(|event| match event {
                Event::Transform { into, ids, .. } if !into.known_to.contains(Seat::First) => {
                    Some(ids.truth.clone())
                }
                _ => None,
            })
            .collect();
        assert_eq!(results.len(), 2, "seed {seed}: two hidden transforms");
        for (used, result) in used.iter_mut().zip(&results) {
            *used |= result.contains(&play_id);
        }
    }
    assert_eq!(used, [true; 2], "each transform can make the played card");
}

// 融合の素材は手札から隠れて選ばれ、融合したときに隠れて消滅する。素材の選択とその直後の素材の消滅は同じ個体を使う。
#[test]
fn a_hidden_material_leave_uses_the_picked_materials() {
    let db = db();
    let mut game = world(
        &db,
        &[BLANK_SPELL],
        &[1, 2, 3, 4],
        &[DOUBLE_FUSE_SPELL, 1, 2, 3],
        &[3, 3, 3],
        1,
    );
    end_turn(&mut game, &db);
    game.step(&db, Action::Fuse { hand: 0 })
        .expect("fuse the spell");
    let first = hand_index(&game, Seat::Second, 1);
    game.step(&db, Action::Choose(Pick::Hand(first)))
        .expect("choose the first material");
    let second = hand_index(&game, Seat::Second, 2);
    game.step(&db, Action::Choose(Pick::Hand(second)))
        .expect("choose the second material");
    if matches!(game.phase, Phase::Choosing(_)) {
        game.step(&db, Action::Choose(Pick::Done))
            .expect("finish the choices");
    }
    // 融合したカードは手札に残る。素材を消滅させた後にそのカードをプレイする。
    play(&mut game, &db, Seat::Second, DOUBLE_FUSE_SPELL);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 0..20 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "seed {seed}: {report:?}");
        // 素材の選択とその直後の素材の消滅が同じ個体を使う。
        let mut picked = Vec::new();
        let mut banished = None;
        for event in candidate.hypothesis.completed.events() {
            match event {
                Event::Pick {
                    from:
                        Selector::Choice {
                            filter: ChoiceFilter::FusionMaterial(_),
                            ..
                        },
                    picked: ids,
                    ..
                } => picked.extend(ids.truth.iter().copied()),
                Event::Leave {
                    to: LeaveTo::Banished,
                    cards,
                    ..
                } if banished.is_none() => banished = Some(cards.truth.clone()),
                _ => {}
            }
        }
        picked.sort_unstable();
        let mut banished = banished.expect("the materials leave the hand");
        banished.sort_unstable();
        assert_eq!(picked, banished, "seed {seed}");
    }
}

// 融合の素材は手札から隠れて選ばれる。後でプレイされる個体を、ほかに素材にできる個体があるうちは素材に選ぶと、公開の時点で手札に無くなる。
#[test]
fn a_hidden_material_pick_keeps_the_card_that_is_played_later() {
    let db = db();
    let mut game = world(
        &db,
        &[BLANK_SPELL],
        &[1, 2, 3, 4],
        &[DOUBLE_FUSE_SPELL, FAT, 1, 2],
        &[3; 5],
        1,
    );
    end_turn(&mut game, &db);
    game.step(&db, Action::Fuse { hand: 0 })
        .expect("fuse the spell");
    let first = hand_index(&game, Seat::Second, 1);
    game.step(&db, Action::Choose(Pick::Hand(first)))
        .expect("choose the first material");
    let second = hand_index(&game, Seat::Second, 2);
    game.step(&db, Action::Choose(Pick::Hand(second)))
        .expect("choose the second material");
    if matches!(game.phase, Phase::Choosing(_)) {
        game.step(&db, Action::Choose(Pick::Done))
            .expect("finish the choices");
    }
    // `FAT` は素材に選ばず、融合の後にプレイする。
    play(&mut game, &db, Seat::Second, FAT);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 0..20 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "seed {seed}: {report:?}");
    }
}

// 手札のランダムな選択の直後に、同じ席の別の領域（デッキ）から隠れて出るカードがあっても、その移動に手札の個体を使ってはならない。
// 結び付けるのは、同じ席・同じ領域の選択だけ。
#[test]
fn a_hand_pick_does_not_take_the_cards_of_a_hidden_deck_leave() {
    let db = db();
    let mut game = world(
        &db,
        &[BLANK_SPELL],
        &[1, 2, 3, 4],
        &[CROSS_ZONE_SPELL, 1, 2],
        &[3; 5],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, CROSS_ZONE_SPELL);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 0..20 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "seed {seed}: {report:?}");
    }
}

// 見えずに変身した結果と、その後に公開の変身でできる結果が、どちらも後でプレイされる。
// 先の見えない変身が、後の公開の変身のための当て先を取ってはならない。
#[test]
fn a_hidden_transform_does_not_take_the_result_of_a_later_public_transform() {
    let db = db();
    // 相手の初期の手札はカード1枚。融合するアミュレットと素材と公開の変身の当て先を引く。
    let mut game = world(
        &db,
        &[1],
        &[1, 2, 3],
        &[1],
        &[2, 3, CHOOSE_TRANSFORM_FOLLOWER, FUSING_AMULET],
        1,
    );
    for (seat, card) in [
        (Seat::Second, CHOOSE_TRANSFORM_FOLLOWER),
        (Seat::First, 1),
        (Seat::Second, 2),
        (Seat::First, 2),
        (Seat::Second, FUSING_AMULET),
        (Seat::First, 3),
        (Seat::Second, 3),
    ] {
        let values = next_draw_value(&game, seat, card);
        end_turn_with(&mut game, &db, values);
    }
    let amulet = hand_index(&game, Seat::Second, FUSING_AMULET);
    fuse(&mut game, &db, amulet);
    play(&mut game, &db, Seat::Second, CHOOSE_TRANSFORM_FOLLOWER);
    choose_hand(&mut game, &db, 0);
    // 公開の変身の結果を先に、見えずに変身した結果を後にプレイする。
    let grown = hand_index(&game, Seat::Second, GROWN_TOKEN);
    game.step(&db, Action::Play { hand: grown })
        .expect("the public transform's result is played");
    let fused = hand_index(&game, Seat::Second, FUSED_TOKEN);
    game.step(&db, Action::Play { hand: fused })
        .expect("the hidden transform's result is played");
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    // 相手の初期の個体と同じ枚数で、見えた `CHOOSE_TRANSFORM_FOLLOWER` と `GROWN_TOKEN` を含むデッキ。
    let prior = KnownList::new(
        [CHOOSE_TRANSFORM_FOLLOWER, GROWN_TOKEN, FUSING_AMULET, 1, 2]
            .into_iter()
            .map(CardId::new)
            .collect(),
    );
    for seed in 0..20 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "seed {seed}: {report:?}");
        assert_eq!(
            candidate.game.player(Seat::Second).hand.len(),
            game.player(Seat::Second).hand.len(),
            "seed {seed}: both results left the hand"
        );
    }
}

// 手札の見えない変身と、選んで変身させる公開の効果が、同じ種類のカードを作る。
// 後で出るカードがどちらの結果かは、観測者には区別できない。
#[test]
fn either_transform_in_hand_can_make_the_card_played_later() {
    let db = db();
    let mut game = world(
        &db,
        &[1],
        &[1, 2, 3],
        &[BOOST_SPELL, GROWING_SPELL, 1, CHOOSE_TRANSFORM_FOLLOWER],
        &[2, 3],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, BOOST_SPELL);
    play(&mut game, &db, Seat::Second, CHOOSE_TRANSFORM_FOLLOWER);
    choose_hand(&mut game, &db, 1);
    // 公開の変身の結果だけをプレイする。見えずに変身した結果は手札に残る。
    game.step(&db, Action::Play { hand: 1 })
        .expect("the public transform's result is played");
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let public_id = knowledge
        .events()
        .iter()
        .rev()
        .find_map(|event| match event {
            KnowledgeEvent::Leave {
                cards: Reveal::Known(ids),
                kinds: Reveal::Known(kinds),
                ..
            } if kinds.first() == Some(&CardId::new(GROWN_TOKEN)) => ids.first().copied(),
            _ => None,
        })
        .expect("the played token's id");
    // 相手の初期の個体と同じ枚数で、見えた `GROWN_TOKEN`・`BOOST_SPELL`・`CHOOSE_TRANSFORM_FOLLOWER` を含むデッキ。
    let prior = KnownList::new(
        [
            GROWN_TOKEN,
            BOOST_SPELL,
            CHOOSE_TRANSFORM_FOLLOWER,
            GROWING_SPELL,
            1,
            2,
        ]
        .into_iter()
        .map(CardId::new)
        .collect(),
    );
    let (mut hidden, mut public) = (false, false);
    for seed in 0..40 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "seed {seed}: {report:?}");
        for event in candidate.hypothesis.completed.events() {
            match event {
                cardsim_core::Event::Private { event, .. } => {
                    if let cardsim_core::Event::Transform { ids, .. } = event.as_ref() {
                        hidden |= ids.truth.contains(&public_id);
                    }
                }
                cardsim_core::Event::Transform { ids, .. } => {
                    public |= ids.truth.contains(&public_id);
                }
                _ => {}
            }
        }
    }
    assert!(hidden, "the hidden transform can make the played card");
    assert!(public, "the chosen transform can make the played card");
}

// 処理待ちの【スペルブースト時】によるデッキ内の変身を記録からたどり直し、相手の知識から作った候補を検査する [rule:in-hand.held-at-resolve]。
#[test]
fn a_hidden_deck_transform_replays_and_passes_the_checker() {
    use cardsim_belief::replay_truth;
    use cardsim_core::{
        Ability, CardDef, CardKind as CoreKind, Effect as CoreEffect, Trigger, Value,
    };
    const RETURN_AND_BOOST: u32 = 300;
    let mut db = db();
    db.insert(CardDef {
        id: CardId::new(RETURN_AND_BOOST),
        name: "belief test return and boost".to_string(),
        kind: CoreKind::Spell,
        cost: 0,
        abilities: vec![Ability::new(
            Trigger::Spell,
            CoreEffect::Seq(vec![
                CoreEffect::HandAllToDeck,
                CoreEffect::Spellboost(
                    cardsim_core::effect::Target::AllyHandCards,
                    Value::Const(1),
                ),
            ]),
        )],
        ..Default::default()
    });
    let mut game = world(
        &db,
        &[1],
        &[1; 6],
        &[RETURN_AND_BOOST, GROWING_SPELL],
        &[1; 6],
        3,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, RETURN_AND_BOOST);
    assert!(
        game.player(Seat::Second)
            .deck
            .iter()
            .any(|c| c.card() == CardId::new(GROWN_TOKEN)),
        "the queued spellboost transforms the returned card in the deck"
    );
    let trace = game.trace().expect("sealed");
    let reserves = replay_truth(&db, trace).expect("the deck transform replays");
    assert!(
        reserves[Seat::Second.index()]
            .deck
            .iter()
            .any(|c| c.card() == CardId::new(GROWN_TOKEN))
    );
    assert!(
        reserves[Seat::Second.index()]
            .deck
            .iter()
            .all(|c| c.card() != CardId::new(GROWING_SPELL))
    );

    let owner = PlayerKnowledge::observe(&game, Seat::Second).expect("owner knowledge");
    assert!(owner.events().iter().any(|event| matches!(
        event,
        KnowledgeEvent::Transform {
            into: Reveal::Known(into),
            ..
        } if *into == CardId::new(GROWN_TOKEN)
    )));
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("opponent knowledge");
    assert!(
        !knowledge
            .events()
            .iter()
            .any(|event| matches!(event, KnowledgeEvent::Transform { .. })),
        "the deck transform is hidden from the opponent"
    );
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    // 候補の世界でも、相手の手札にそのカードを置いた候補では、デッキの中で変身している。
    // 変身後のカードはデッキのリストに無いトークンなので、候補のデッキにあれば作り直しが変身を当てた。
    let mut transformed = 0;
    for seed in 0..60 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "seed {seed}: {report:?}");
        if candidate
            .game
            .player(Seat::Second)
            .deck
            .iter()
            .any(|c| c.card() == CardId::new(GROWN_TOKEN))
        {
            transformed += 1;
        }
    }
    assert!(
        transformed > 0,
        "some candidate puts the card in the hand and transforms it in the deck"
    );
}

// 同じ個体には別のターンにまた融合できるので、デッキに1枚の種類に2回融合してもよい [rule:fusion.in-hand-once]。
#[test]
fn fusing_the_same_card_on_two_turns_needs_one_individual() {
    let db = db();
    let mut game = world(&db, &[], &[1; 6], &[FUSE_SPELL, 1, 1], &[3, 3, 3], 1);
    end_turn(&mut game, &db);
    fuse(&mut game, &db, 0);
    end_turn(&mut game, &db);
    end_turn(&mut game, &db);
    fuse(&mut game, &db, 0);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 0..20 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "seed {seed}: {report:?}");
        assert_eq!(
            fused_in_candidate(&candidate, FUSE_SPELL, game.turn),
            1,
            "seed {seed}"
        );
    }
}

/// 融合の変身先は両者に見える [rule:fusion.revealed]。変身先が素材のコストで決まるなら、候補の素材もそのコストに合う。
#[test]
fn a_candidate_fuses_materials_that_lead_to_the_seen_transform() {
    let db = db();
    for (material, into) in [(COSTLY, GROWN_TOKEN), (CHEAP, FUSED_TOKEN)] {
        let hand = [COST_FUSE_SPELL, CHEAP, COSTLY, CHEAP, COSTLY];
        let mut game = world(&db, &[], &[1; 6], &hand, &[CHEAP, COSTLY, CHEAP, COSTLY], 1);
        end_turn(&mut game, &db);
        let fusing = hand_index(&game, Seat::Second, COST_FUSE_SPELL);
        game.step(&db, Action::Fuse { hand: fusing }).expect("fuse");
        let chosen = hand_index(&game, Seat::Second, material);
        choose_hand(&mut game, &db, chosen);
        let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
        assert!(
            knowledge.events().iter().any(|event| matches!(
                event,
                KnowledgeEvent::Transform { into: Reveal::Known(card), .. } if card.raw() == into
            )),
            "the transform is public"
        );
        let truth = truth_passes(&db, &game);
        let prior = KnownList::new(truth.opponent_deck.clone());
        for seed in 0..20 {
            let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
            let fused: Vec<u32> = candidate
                .hypothesis
                .completed
                .events()
                .filter_map(|event| match event {
                    Event::Mutate {
                        op: ReserveMutation::Fuse { materials, .. },
                        ..
                    } => Some(materials.iter().map(|card| card.raw())),
                    _ => None,
                })
                .flatten()
                .collect();
            assert_eq!(fused, [material], "seed {seed}");
        }
        // 素材だけを別のコストのカードに替えた仮説は、検査器が落とす。
        let gone = truth
            .completed
            .events()
            .find_map(|event| match event {
                Event::Leave {
                    to: LeaveTo::Banished,
                    cards,
                    ..
                } => cards.truth.first().copied(),
                _ => None,
            })
            .expect("the material left the hand");
        let other = CardId::new(if material == COSTLY { CHEAP } else { COSTLY });
        let mut completed = Trace::new();
        for event in truth.completed.events() {
            let mut event = event.clone();
            match &mut event {
                Event::Enter {
                    source: cardsim_core::EnterSource::Initial { card },
                    cards,
                    ..
                } if cards.truth == [gone] => card.truth = other,
                Event::Leave {
                    to: LeaveTo::Banished,
                    kinds,
                    ..
                } => kinds.truth = vec![other],
                Event::Mutate {
                    op: ReserveMutation::Fuse { materials, .. },
                    ..
                } => *materials = vec![other],
                _ => {}
            }
            completed.push(event);
        }
        let wrong = Hypothesis {
            opponent_deck: truth.opponent_deck,
            completed,
        };
        let report = check(&db, &knowledge, &wrong);
        assert!(
            report
                .failures
                .iter()
                .any(|finding| finding.kind == CheckKind::FusedResult),
            "{report:?}"
        );
    }
}
// 名指しで加えた個体が手札を離れた後の融合には、別の個体が要る。
#[test]
fn a_named_card_that_left_the_hand_does_not_hold_a_fusion() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[ADD_FUSE_SPELL, FUSE_SPELL, 1, 1],
        &[3, 3, 3],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, ADD_FUSE_SPELL);
    let added = game.player(Seat::Second).hand.len() - 1;
    game.step(&db, cardsim_core::Action::Play { hand: added })
        .expect("play the added card");
    fuse(&mut game, &db, 0);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 0..20 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "seed {seed}: {report:?}");
        assert_eq!(
            fused_in_candidate(&candidate, FUSE_SPELL, game.turn),
            1,
            "seed {seed}"
        );
    }
}

// 融合の素材は個体が隠れるので、名指しの個体が手札に残っているとは限らない。別のターンの融合には別の個体を用意する。
#[test]
fn a_named_card_used_as_a_hidden_material_does_not_hold_a_later_fusion() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[ADD_FUSE_SPELL, FUSE_SPELL, 1],
        &[3, 3, 3],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, ADD_FUSE_SPELL);
    // 手札の最後は加えた個体で、それを素材にする。
    fuse(&mut game, &db, 0);
    end_turn(&mut game, &db);
    end_turn(&mut game, &db);
    fuse(&mut game, &db, 0);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 0..40 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "seed {seed}: {report:?}");
        assert_eq!(
            fused_in_candidate(&candidate, FUSE_SPELL, game.turn),
            1,
            "seed {seed}"
        );
    }
}

// 同じターンに名指しの個体と別の個体へ融合すれば、どちらも手札にあった。
#[test]
fn a_named_card_and_another_are_both_fused_in_a_turn() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[ADD_FUSE_SPELL, FUSE_SPELL, 1, 1],
        &[3, 3, 3],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, ADD_FUSE_SPELL);
    // 手札は初期の個体・素材2枚・加えた個体の順。融合すると1枚引くので、次の融合の素材は引いたカード。
    let added = game.player(Seat::Second).hand.len() - 1;
    game.step(&db, cardsim_core::Action::Fuse { hand: added })
        .expect("fuse the added card");
    choose_hand(&mut game, &db, 1);
    fuse(&mut game, &db, 0);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    assert_two_fusion_targets(&db, &knowledge, &prior, game.turn);
}

/// どの候補の経歴でも2回の融合が別の個体に掛かることと、2枚とも手札に残る候補があることを確かめる。
/// 素材のカードは見えないので、先に融合した個体を次の融合の素材にした経歴もある。
fn assert_two_fusion_targets(
    db: &CardDb,
    knowledge: &PlayerKnowledge,
    prior: &KnownList,
    turn: u32,
) {
    let mut both_kept = false;
    for seed in 0..40 {
        let candidate = generate(db, knowledge, prior, seed).expect("candidate");
        let report = check(db, knowledge, &candidate.hypothesis);
        assert!(report.passed(), "seed {seed}: {report:?}");
        let targets: Vec<InstanceId> = candidate
            .hypothesis
            .completed
            .events()
            .filter_map(|event| match event {
                Event::Pick {
                    from: cardsim_core::Selector::FuseTarget { .. },
                    picked,
                    ..
                } => Some(picked.truth.clone()),
                _ => None,
            })
            .flatten()
            .collect();
        assert_eq!(targets.len(), 2, "seed {seed}");
        assert_ne!(targets[0], targets[1], "seed {seed}");
        both_kept |= fused_in_candidate(&candidate, FUSE_SPELL, turn) == 2;
    }
    assert!(both_kept, "some candidate keeps both fused cards");
}

/// 候補の相手の手札で、`turn` に融合した `card` の数。
fn fused_in_candidate(candidate: &cardsim_belief::Candidate, card: u32, turn: u32) -> usize {
    candidate
        .game
        .player(Seat::Second)
        .hand
        .iter()
        .filter(|h| h.card() == CardId::new(card) && h.state().fused_turn == turn)
        .count()
}

// 融合したカードの種類は公開なので、候補はその種類に融合する [rule:fusion.revealed]。
#[test]
fn a_candidate_fuses_the_public_kind() {
    let db = db();
    let mut game = world(&db, &[], &[1; 6], &[FUSE_SPELL, 1], &[3, 3, 3], 1);
    end_turn(&mut game, &db);
    fuse(&mut game, &db, 0);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 0..20 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "seed {seed}: {report:?}");
        assert_eq!(
            fused_in_candidate(&candidate, FUSE_SPELL, game.turn),
            1,
            "seed {seed}"
        );
    }
}

// 1枚への【融合】は1ターンに1回なので、同じターンに同名へ2回融合すれば2つの個体に融合した [rule:fusion.revealed] [rule:fusion.in-hand-once]。
#[test]
fn two_fusions_in_a_turn_use_two_individuals_in_a_candidate() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[FUSE_SPELL, FUSE_SPELL, 1, 1],
        &[3, 3, 3],
        1,
    );
    end_turn(&mut game, &db);
    fuse(&mut game, &db, 0);
    fuse(&mut game, &db, 1);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    assert_two_fusion_targets(&db, &knowledge, &prior, game.turn);
}

// 公開されていない変身は、手札に変身できるカードがあれば、それをその変身先にする。
#[test]
fn a_hidden_transform_not_yet_published_turns_a_card_that_can_transform() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[GROWING_SPELL, BOOST_SPELL, 1],
        &[2, 3, 4, 5, 6, 1],
        3,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, BOOST_SPELL);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    let mut grown = 0;
    for seed in 0..40 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let hand = &candidate.game.player(Seat::Second).hand;
        if hand.iter().any(|c| c.card() == CardId::new(GROWN_TOKEN)) {
            grown += 1;
            assert!(
                !hand.iter().any(|c| c.card() == CardId::new(GROWING_SPELL)),
                "seed {seed}: the card that transforms is gone"
            );
        }
    }
    assert!(grown > 0, "some candidates hold the source in hand");
}

// 安く払ったカードは、コストが下がる前に手札にあった。引くのを期限まで遅らせると、引き直しが要る。
// 観測者は先攻で、後攻は `DISCOUNT_FOLLOWER` を引いた後にスペルブーストし、次のターンに1安くプレイする。
#[test]
fn a_discounted_card_is_drawn_before_its_discount() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[BOOST_SPELL],
        &[2, 3, 4, 5, 6, DISCOUNT_FOLLOWER],
        3,
    );
    let values = next_draw_value(&game, Seat::Second, DISCOUNT_FOLLOWER);
    end_turn_with(&mut game, &db, values);
    play(&mut game, &db, Seat::Second, BOOST_SPELL);
    let values = next_draw_value(&game, Seat::First, 1);
    end_turn_with(&mut game, &db, values);
    let values = next_draw_value(&game, Seat::Second, 2);
    end_turn_with(&mut game, &db, values);
    play(&mut game, &db, Seat::Second, DISCOUNT_FOLLOWER);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 0..20 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "seed {seed}: {report:?}");
    }
}

// 同じ起点で2枚が下がっても、プレイしたカードの割引は1回ぶん。差の2を埋めるには1回目の起点までに引く。
#[test]
fn another_card_discounted_in_the_same_group_is_not_counted() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[BOOST_SPELL, BOOST_SPELL, DRAW_SPELL],
        &[2, 3, 4, DISCOUNT_FOLLOWER, DISCOUNT_FOLLOWER],
        3,
    );
    let values = next_draw_value(&game, Seat::Second, DISCOUNT_FOLLOWER);
    end_turn_with(&mut game, &db, values);
    play(&mut game, &db, Seat::Second, BOOST_SPELL);
    let values = next_draw_value(&game, Seat::Second, DISCOUNT_FOLLOWER);
    play_with(&mut game, &db, Seat::Second, DRAW_SPELL, values);
    play(&mut game, &db, Seat::Second, BOOST_SPELL);
    let first = game
        .player(Seat::Second)
        .hand
        .iter()
        .position(|c| {
            c.card() == CardId::new(DISCOUNT_FOLLOWER) && c.state().cost.permanent() == -2
        })
        .expect("the card drawn first is discounted twice");
    game.step(&db, cardsim_core::Action::Play { hand: first })
        .expect("play");
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 0..40 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "seed {seed}: {report:?}");
    }
}

// 経歴を進め直す場合も、同じ入力からは同じ候補ができる。
#[test]
fn a_restarted_candidate_is_the_same_for_the_same_input() {
    let db = db();
    let game = shared_hand_grant_game(&db);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    let mut restarted = 0;
    for seed in 0..40 {
        let a = generate(&db, &knowledge, &prior, seed);
        let b = generate(&db, &knowledge, &prior, seed);
        let (a, b) = match (a, b) {
            (Ok(a), Ok(b)) => (a, b),
            (a, b) => {
                assert_eq!(a.err(), b.err(), "seed {seed}");
                continue;
            }
        };
        assert_eq!(a.game, b.game, "seed {seed}");
        assert_eq!(a.hypothesis.opponent_deck, b.hypothesis.opponent_deck);
        assert_eq!(a.approximations, b.approximations, "seed {seed}");
        assert_eq!(a.restarts, b.restarts, "seed {seed}");
        restarted += usize::from(a.restarts > 0);
    }
    assert!(restarted > 0, "no candidate of 40 was restarted");
}

/// 事前分布を引いた回数を数える。
struct CountingPrior {
    inner: KnownList,
    samples: Cell<usize>,
}

impl DeckPrior for CountingPrior {
    fn sample(&self, seen: &CardCounts, rng: &mut Rng) -> Option<Vec<CardId>> {
        self.samples.set(self.samples.get() + 1);
        self.inner.sample(seen, rng)
    }
}

/// 候補を作るために経歴をたどった回数だけ残り回数が減る。
/// 残り回数が足りなければ使い切って上限に達する。最初から0ならデッキも引かない。
#[test]
fn the_remaining_attempts_shrink_by_the_walks_of_a_made_candidate() {
    let db = db();
    let game = shared_hand_grant_game(&db);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = CountingPrior {
        inner: KnownList::new(truth.opponent_deck),
        samples: Cell::new(0),
    };
    let generator = Generator::new(&db, &knowledge);
    let mut restarted = 0;
    for seed in 0..40 {
        let mut left = ATTEMPT_LIMIT;
        let Ok(candidate) = generator.generate_within(&prior, seed, &mut left) else {
            assert_eq!(left, 0, "seed {seed}");
            continue;
        };
        assert_eq!(
            left,
            ATTEMPT_LIMIT - (candidate.restarts + 1),
            "seed {seed}"
        );
        let mut exact = candidate.restarts + 1;
        let same = generator
            .generate_within(&prior, seed, &mut exact)
            .expect("enough attempts");
        assert_eq!(same.game, candidate.game, "seed {seed}");
        assert_eq!(exact, 0, "seed {seed}");
        if candidate.restarts > 0 {
            restarted += 1;
            let mut short = candidate.restarts;
            let result = generator.generate_within(&prior, seed, &mut short);
            assert_eq!(
                result.err(),
                Some(GenerateError::LimitReached),
                "seed {seed}"
            );
            assert_eq!(short, 0, "seed {seed}");
        }
    }
    assert!(restarted > 0, "no candidate of 40 was restarted");

    let drawn = prior.samples.get();
    let result = generator.generate_within(&prior, 0, &mut 0);
    assert_eq!(result.err(), Some(GenerateError::LimitReached));
    assert_eq!(prior.samples.get(), drawn);
}

// 候補は自分が選んだ手札で能力を働かせ直す。スペルブーストの前に引いた `DISCOUNT_FOLLOWER` は必ず下がっている。
#[test]
fn a_candidate_fires_hand_abilities_on_its_own_hand() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[BOOST_SPELL],
        &[
            2,
            3,
            DISCOUNT_FOLLOWER,
            DISCOUNT_FOLLOWER,
            DISCOUNT_FOLLOWER,
        ],
        3,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, BOOST_SPELL);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    let mut drew = 0;
    for seed in 0..40 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "seed {seed}: {report:?}");
        for card in &candidate.game.player(Seat::Second).hand {
            if card.card() == CardId::new(DISCOUNT_FOLLOWER) {
                drew += 1;
                // スペルのプレイと `BOOST_SPELL` の効果の2回ぶん下がる。
                assert_eq!(card.state().cost.permanent(), -2, "seed {seed}");
            }
        }
    }
    assert!(drew > 0, "some candidates drew the card");
}

// 公開の変身の枚数は知識に無い。候補は当て先を自分の手札で評価して、適合するカードすべてを変身させる。
#[test]
fn a_candidate_transforms_every_card_the_public_selector_matches() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[ZONE_TRANSFORM_SPELL, 1, 2, BLANK_SPELL],
        &[3, 4, BLANK_SPELL, BLANK_SPELL],
        3,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, ZONE_TRANSFORM_SPELL);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    let mut grown = 0;
    for seed in 0..20 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "seed {seed}: {report:?}");
        let hand = &candidate.game.player(Seat::Second).hand;
        assert!(
            hand.iter()
                .all(|c| db.get(c.card()).cost > 1 || c.card() == CardId::new(GROWN_TOKEN)),
            "seed {seed}: {hand:?}"
        );
        grown += hand
            .iter()
            .filter(|c| c.card() == CardId::new(GROWN_TOKEN))
            .count();
    }
    assert!(grown > 0);
}

// 候補は、真の対局で選べるカードが無くても、自分の手札に選べるカードがあれば選ぶ。実機でも選べるなら必ず選ぶ。
#[test]
fn a_candidate_decides_a_hand_choice_from_its_own_hand() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[CHOOSE_BUFF_FOLLOWER, BLANK_SPELL, BLANK_SPELL],
        &[1, 2, BLANK_SPELL, BLANK_SPELL],
        3,
    );
    end_turn(&mut game, &db);
    let drawn = game.player(Seat::Second).hand.last().expect("drew").card();
    if db.get(drawn).kind == cardsim_core::CardKind::Follower {
        return;
    }
    play(&mut game, &db, Seat::Second, CHOOSE_BUFF_FOLLOWER);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 0..30 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "seed {seed}: {report:?}");
        let followers: Vec<_> = candidate
            .game
            .player(Seat::Second)
            .hand
            .iter()
            .filter(|c| db.get(c.card()).kind == cardsim_core::CardKind::Follower)
            .collect();
        if !followers.is_empty() {
            assert_eq!(
                followers.iter().filter(|c| c.atk_mod_total() == 1).count(),
                1,
                "seed {seed}: {followers:?}"
            );
        }
    }
}

// スペルの選択に選べるカードが無い試行は、公開のプレイと矛盾するので引き直す [rule:choose.not-enough]。
#[test]
fn a_candidate_can_choose_for_a_played_spell() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[CHOOSE_BUFF_SPELL, 1, BLANK_SPELL],
        &[BLANK_SPELL; 5],
        3,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, CHOOSE_BUFF_SPELL);
    cardsim_core::Game::step(
        &mut game,
        &db,
        cardsim_core::Action::Choose(cardsim_core::Pick::Hand(0)),
    )
    .expect("choose");
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 0..30 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "seed {seed}: {report:?}");
    }
}

/// 引いて燃えたカードの種類は持ち主が知る。候補でもその種類の個体を燃やす。
#[test]
fn a_burned_card_keeps_its_published_kind_in_the_candidate() {
    let db = db();
    let mut game = world(&db, &[1; 9], &[2, 3], &[], &[1; 6], 1);
    for _ in 0..4 {
        end_turn(&mut game, &db);
    }
    assert_eq!(game.player(Seat::First).cemetery, 2);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 0..30 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "seed {seed}: {report:?}");
    }
}

// 観測者自身の手札の消滅は、相手の候補の `banished` に入らない [rule:leave.banish-hand-hidden]。
#[test]
fn the_observers_own_banish_stays_out_of_the_opponents_banished() {
    let db = db();
    let mut game = world(
        &db,
        &[BANISH_HAND_SPELL, 2],
        &[],
        &[BANISH_HAND_SPELL, 4],
        &[4],
        1,
    );
    // 先攻（観測者）が自分の手札を消滅させる。
    play(&mut game, &db, Seat::First, BANISH_HAND_SPELL);
    let observer_banished = game.player(Seat::First).banished.clone();
    assert_eq!(observer_banished, vec![CardId::new(2)]);
    end_turn(&mut game, &db);
    // 後攻（相手）も自分の手札を消滅させる。手札は4コストの2枚だけなので、消えるのは4。
    play(&mut game, &db, Seat::Second, BANISH_HAND_SPELL);
    assert_eq!(
        game.player(Seat::Second).banished,
        vec![CardId::new(4)],
        "the opponent banished the 4"
    );

    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 0..10 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let banished = &candidate.game.player(Seat::Second).banished;
        assert_eq!(
            banished,
            &vec![CardId::new(4)],
            "seed {seed}: the guess is the opponent's 4, not the observer's 2"
        );
    }
}

// 手札からランダムに1枚捨てる選択で、後でプレイする個体を選ぶと、プレイの時点でその個体が手札に無くなる。
// ほかに選べる個体があるうちは、後で公開される個体を選ばない。
#[test]
fn a_hidden_discard_pick_keeps_the_card_that_is_played_later() {
    let db = db();
    let mut tested = 0;
    for seed in 0..=30u64 {
        let mut game = world(
            &db,
            &[],
            &[1; 6],
            &[RANDOM_DISCARD_SPELL, FAT, 1],
            &[2, 3, 4, 5, 6, 2],
            seed,
        );
        end_turn(&mut game, &db);
        play(&mut game, &db, Seat::Second, RANDOM_DISCARD_SPELL);
        // 真の対局で `FAT` を捨てた盤面は使えない（後でプレイできない）。
        if !game
            .player(Seat::Second)
            .hand
            .iter()
            .any(|h| h.card() == CardId::new(FAT))
        {
            continue;
        }
        play(&mut game, &db, Seat::Second, FAT);
        let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
        let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
        let prior = KnownList::new(truth.opponent_deck.clone());
        for gseed in 0..20u64 {
            let candidate = generate(&db, &knowledge, &prior, gseed).expect("candidate");
            let report = check(&db, &knowledge, &candidate.hypothesis);
            assert!(report.passed(), "seed {seed} gseed {gseed}: {report:?}");
        }
        tested += 1;
    }
    assert!(tested > 0, "no seed kept the card that is played later");
}

// 手札のフォロワーを選んで変身させる選択でも、後でプレイする個体を選ぶと、プレイの時点でその個体が手札に無くなる。
// ほかに選べる個体があるうちは選ばない。
#[test]
fn a_hidden_transform_pick_keeps_the_card_that_is_played_later() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[CHOOSE_TRANSFORM_FOLLOWER, FAT, 1],
        &[2, 3, 4, 5, 6, 2],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, CHOOSE_TRANSFORM_FOLLOWER);
    let chosen = hand_index(&game, Seat::Second, 1);
    choose_hand(&mut game, &db, chosen);
    play(&mut game, &db, Seat::Second, FAT);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for gseed in 0..20u64 {
        let candidate = generate(&db, &knowledge, &prior, gseed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "gseed {gseed}: {report:?}");
    }
}

// 手札に残る選択（覚えるだけ）では、後でプレイする個体を選んでも矛盾しない。避けずに、seed によっては選ぶ（分布を偏らせていないことの見張り）。
#[test]
fn a_hidden_pick_that_keeps_the_card_in_hand_may_take_the_card_played_later() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[CROSS_ZONE_SPELL, FAT, 1],
        &[2, 3, 4, 5, 6, 2],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, CROSS_ZONE_SPELL);
    play(&mut game, &db, Seat::Second, FAT);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    let fat = knowledge
        .events()
        .iter()
        .rev()
        .find_map(|event| match event {
            KnowledgeEvent::Leave {
                cards: Reveal::Known(ids),
                kinds: Reveal::Known(kinds),
                ..
            } if kinds.first() == Some(&CardId::new(FAT)) => ids.first().copied(),
            _ => None,
        })
        .expect("the played FAT");
    let mut picked_fat = 0;
    for gseed in 0..40u64 {
        let candidate = generate(&db, &knowledge, &prior, gseed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "gseed {gseed}: {report:?}");
        for event in candidate.hypothesis.completed.events() {
            if let Event::Pick {
                from:
                    Selector::Zone {
                        zone: ReserveZone::Hand,
                        ..
                    },
                picked,
                ..
            } = event
                && picked.truth.contains(&fat)
            {
                picked_fat += 1;
            }
        }
    }
    assert!(
        picked_fat > 0,
        "the card that is played later was never picked"
    );
}

// 手札のスペルを変身させてできる種類のトークンが後で公開されるとき、変身の元の選択が空の世界は知識と矛盾する。
// 隠れた引きは、変身の時点で手札に適合するカードがあるように1枚置く。
#[test]
fn a_transform_that_needs_a_hand_card_places_one() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[PROOF_FOLLOWER, BLANK_SPELL, 1, 2],
        &[
            BLANK_SPELL,
            BLANK_SPELL,
            BLANK_SPELL,
            BLANK_SPELL,
            BLANK_SPELL,
            3,
        ],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, PROOF_FOLLOWER);
    play(&mut game, &db, Seat::Second, GROWN_TOKEN);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for gseed in 0..20u64 {
        let candidate = generate(&db, &knowledge, &prior, gseed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "gseed {gseed}: {report:?}");
    }
}
// 手札のフォロワーを選んで変身させる（プレイヤーの選択）ときも、変身の元の選択が空の世界は知識と矛盾する。
// 隠れた引きは、選択の時点で絞りに適合するカードが手札にあるように1枚置く。
#[test]
fn a_choice_transform_that_needs_a_hand_card_places_one() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[CHOOSE_TRANSFORM_FOLLOWER, FAT, 2],
        &[
            BLANK_SPELL,
            BLANK_SPELL,
            BLANK_SPELL,
            BLANK_SPELL,
            BLANK_SPELL,
            3,
        ],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, CHOOSE_TRANSFORM_FOLLOWER);
    let chosen = hand_index(&game, Seat::Second, FAT);
    choose_hand(&mut game, &db, chosen);
    play(&mut game, &db, Seat::Second, GROWN_TOKEN);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for gseed in 0..20u64 {
        let candidate = generate(&db, &knowledge, &prior, gseed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "gseed {gseed}: {report:?}");
    }
}

// マリガンで戻る位置への隠れた引きは、後で公開される個体を引かない。引くと、その個体はマリガンでデッキに戻り、公開の時点で手札に無くなる。
#[test]
fn a_mulliganed_draw_does_not_take_the_card_that_is_played_later() {
    let db = db();
    let deck: Vec<CardId> = [
        CHOOSE_TRANSFORM_FOLLOWER,
        ADD_TOKEN_SPELL,
        FAT,
        FREE_DRAW_SPELL,
        BLANK_SPELL,
        BLANK_SPELL,
        BLANK_SPELL,
        BLANK_SPELL,
        BLANK_SPELL,
        BLANK_SPELL,
    ]
    .map(CardId::new)
    .to_vec();
    // 初手は値で決める：先攻は BLANK_SPELL 4枚、後攻は遊ぶカードを4枚引く。
    let mut opening = Vec::new();
    for _ in 0..4 {
        opening.push(cardsim_core::RandomValue::DeckCard {
            seat: Seat::First,
            card: CardId::new(BLANK_SPELL),
            state: None,
        });
    }
    for card in [
        CHOOSE_TRANSFORM_FOLLOWER,
        ADD_TOKEN_SPELL,
        FAT,
        FREE_DRAW_SPELL,
    ] {
        opening.push(cardsim_core::RandomValue::DeckCard {
            seat: Seat::Second,
            card: CardId::new(card),
            state: None,
        });
    }
    let (_, game) = cardsim_core::Game::new_with(
        &db,
        [deck.clone(), deck],
        cardsim_core::Values::new(opening),
    );
    let mut game = game.expect("a valid setup");
    // この対局は乱数の種を持たないので、運の要らない手も空の値の列で指す。
    deal(&mut game, &db, Action::Mulligan { swap: 0 }, Vec::new());
    // 後攻の引き直しと、その後の先攻のターン開始の引き。
    let values = vec![
        cardsim_core::RandomValue::DeckCard {
            seat: Seat::Second,
            card: CardId::new(BLANK_SPELL),
            state: None,
        },
        cardsim_core::RandomValue::DeckCard {
            seat: Seat::First,
            card: CardId::new(BLANK_SPELL),
            state: None,
        },
    ];
    deal(&mut game, &db, Action::Mulligan { swap: 0b1000 }, values);
    let values = next_draw_value(&game, Seat::Second, BLANK_SPELL);
    end_turn_with(&mut game, &db, values);
    game.players[Seat::Second.index()].pp = 10;
    game.players[Seat::Second.index()].max_pp = 10;
    play_with(&mut game, &db, Seat::Second, ADD_TOKEN_SPELL, Vec::new());
    play_with(
        &mut game,
        &db,
        Seat::Second,
        CHOOSE_TRANSFORM_FOLLOWER,
        Vec::new(),
    );
    let chosen = hand_index(&game, Seat::Second, ADDED_TOKEN);
    choose_hand_with(&mut game, &db, chosen, Vec::new());
    play_with(&mut game, &db, Seat::Second, GROWN_TOKEN, Vec::new());
    play_with(&mut game, &db, Seat::Second, FAT, Vec::new());
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for gseed in 0..20u64 {
        let candidate = generate(&db, &knowledge, &prior, gseed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "gseed {gseed}: {report:?}");
    }
}

// 手札に条件に合うカードが、後で公開される個体だけのときは、別のカードをデッキから引く。
// その個体は選択が避けるので、条件を満たさない。
#[test]
fn a_pinned_only_need_is_not_satisfied_by_the_card_played_later() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[CHOOSE_TRANSFORM_FOLLOWER, FAT, 1],
        &[
            3,
            BLANK_SPELL,
            BLANK_SPELL,
            BLANK_SPELL,
            BLANK_SPELL,
            BLANK_SPELL,
        ],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, CHOOSE_TRANSFORM_FOLLOWER);
    let chosen = hand_index(&game, Seat::Second, 1);
    choose_hand(&mut game, &db, chosen);
    play(&mut game, &db, Seat::Second, GROWN_TOKEN);
    play(&mut game, &db, Seat::Second, FAT);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for gseed in 0..20u64 {
        let candidate = generate(&db, &knowledge, &prior, gseed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "gseed {gseed}: {report:?}");
    }
}

// 手札からデッキに戻す選択でも、後でプレイする個体を選ぶと、公開の時点でその個体が手札に無くなる。
// デッキに戻す移動は `Leave` ではなく `Enter`（`Moved`）で積まれるので、その出来事も避ける側に数える。
#[test]
fn a_hidden_return_to_deck_pick_keeps_the_card_that_is_played_later() {
    let db = db();
    let mut tested = 0;
    for seed in 0..=30u64 {
        let mut game = world(
            &db,
            &[],
            &[1; 6],
            &[HAND_TO_DECK_SPELL, FAT, 1],
            &[2, 3, 4, 5, 6, 2],
            seed,
        );
        end_turn(&mut game, &db);
        play(&mut game, &db, Seat::Second, HAND_TO_DECK_SPELL);
        // 真の対局で `FAT` をデッキに戻した盤面は使えない（後でプレイできない）。
        if !game
            .player(Seat::Second)
            .hand
            .iter()
            .any(|h| h.card() == CardId::new(FAT))
        {
            continue;
        }
        play(&mut game, &db, Seat::Second, FAT);
        let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
        let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
        let prior = KnownList::new(truth.opponent_deck.clone());
        let fat = knowledge
            .events()
            .iter()
            .rev()
            .find_map(|event| match event {
                KnowledgeEvent::Leave {
                    cards: Reveal::Known(ids),
                    kinds: Reveal::Known(kinds),
                    ..
                } if kinds.first() == Some(&CardId::new(FAT)) => ids.first().copied(),
                _ => None,
            })
            .expect("the played FAT");
        for gseed in 0..20u64 {
            let candidate = generate(&db, &knowledge, &prior, gseed).expect("candidate");
            let report = check(&db, &knowledge, &candidate.hypothesis);
            assert!(report.passed(), "seed {seed} gseed {gseed}: {report:?}");
            for event in candidate.hypothesis.completed.events() {
                if let Event::Pick {
                    from:
                        Selector::Zone {
                            zone: ReserveZone::Hand,
                            ..
                        },
                    picked,
                    ..
                } = event
                {
                    assert!(
                        !picked.truth.contains(&fat),
                        "seed {seed} gseed {gseed}: the return-to-deck pick took the card played later"
                    );
                }
            }
        }
        tested += 1;
    }
    assert!(tested > 0, "no seed kept the card that is played later");
}

// 変身の元のコストの条件は、手札のカードは選択と同じ手札のコストで見て、デッキから置くカードはデッキのコストで見る。
// 手札の `COSTLY` は5コストで、デッキでは `DECK_DOWN_SPELL` で2。
#[test]
fn a_required_hand_filter_uses_the_cost_of_each_zone() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[PROOF_CHEAP_FOLLOWER, FAT, COSTLY, DECK_DOWN_SPELL],
        &[
            COSTLY,
            BLANK_SPELL,
            BLANK_SPELL,
            BLANK_SPELL,
            BLANK_SPELL,
            BLANK_SPELL,
        ],
        1,
    );
    end_turn(&mut game, &db);
    game.players[Seat::Second.index()].pp = 10;
    game.players[Seat::Second.index()].max_pp = 10;
    play(&mut game, &db, Seat::Second, DECK_DOWN_SPELL);
    play(&mut game, &db, Seat::Second, PROOF_CHEAP_FOLLOWER);
    play(&mut game, &db, Seat::Second, GROWN_TOKEN);
    play(&mut game, &db, Seat::Second, COSTLY);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for gseed in 0..20u64 {
        let candidate = generate(&db, &knowledge, &prior, gseed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "gseed {gseed}: {report:?}");
    }
}

// 隠れた生成で手札に加わった個体が後でプレイされるとき、見えない変身がその個体の当て先を先に取ると、生成の出来事がその個体を作らず、プレイの時点で手札に無くなる。
// 生成の出来事の分は変身に取らせない。
#[test]
fn a_hidden_transform_does_not_take_the_card_a_hidden_generation_adds() {
    let db = db();
    let mut game = world(
        &db,
        &[BLANK_SPELL],
        &[FAT; 5],
        &[COPY_DECK_SPELL, DYNAMIC_TRANSFORM_SPELL, 1],
        &[2, 3, FAT],
        1,
    );
    end_turn(&mut game, &db);
    // 観測者のデッキの `FAT` のコピーが、隠れた個体として手札の最後に加わる。
    play(&mut game, &db, Seat::Second, COPY_DECK_SPELL);
    play(&mut game, &db, Seat::Second, DYNAMIC_TRANSFORM_SPELL);
    choose_hand(&mut game, &db, 0);
    // コピーをプレイしてから、変身した個体をプレイする。
    let copy = game.player(Seat::Second).hand.len() - 1;
    game.step(&db, Action::Play { hand: copy })
        .expect("play the copy");
    play(&mut game, &db, Seat::Second, FAT);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for gseed in 0..20u64 {
        let candidate = generate(&db, &knowledge, &prior, gseed).expect("candidate");
        let mut replay = cardsim_belief::Replay::new(&db, &[]);
        for event in candidate.hypothesis.completed.events() {
            if let Err(cardsim_belief::ReplayError::MissingInstance(_)) = replay.apply(event)
                && matches!(event, Event::Leave { .. })
            {
                panic!("gseed {gseed}: a Leave missed its instance");
            }
        }
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "gseed {gseed}: {report:?}");
    }
}

// 消滅の条件に合う札は山札に残らない。後でプレイした札が条件に合うなら、消滅の前から手札にあった。
#[test]
fn a_card_matching_a_deck_banish_that_is_played_later_was_not_drawn_after_it() {
    let db = db();
    let mut game = world(
        &db,
        &[BLANK_SPELL],
        &[FAT; 5],
        &[DRAW_SPELL, CROSS_ZONE_SPELL, DRAW_SPELL, 1, 2],
        &[2, 3, 4, 5, BIG, BIG, FAT],
        1,
    );
    let values = next_draw_value(&game, Seat::Second, 2);
    end_turn_with(&mut game, &db, values);
    let values = next_draw_value(&game, Seat::Second, FAT);
    play_with(&mut game, &db, Seat::Second, DRAW_SPELL, values);
    let values = vec![cardsim_core::RandomValue::HandCard {
        seat: Seat::Second,
        position: 0,
        card: CardId::new(DRAW_SPELL),
    }];
    play_with(&mut game, &db, Seat::Second, CROSS_ZONE_SPELL, values);
    let values = next_draw_value(&game, Seat::Second, BIG);
    play_with(&mut game, &db, Seat::Second, DRAW_SPELL, values);
    play(&mut game, &db, Seat::Second, FAT);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for gseed in 0..20u64 {
        let candidate = generate(&db, &knowledge, &prior, gseed).expect("candidate");
        let events: Vec<_> = candidate.hypothesis.completed.events().collect();
        let played = events
            .iter()
            .find_map(|event| match event {
                Event::Leave {
                    to: LeaveTo::Played,
                    kinds,
                    cards,
                    ..
                } if kinds.truth.first() == Some(&CardId::new(FAT)) => cards.truth.first().copied(),
                _ => None,
            })
            .expect("the play is public");
        let banish = events
            .iter()
            .position(|event| {
                matches!(
                    event,
                    Event::Leave {
                        to: LeaveTo::Banished,
                        from: ReserveZone::Deck,
                        ..
                    }
                )
            })
            .expect("the deck banish is public");
        let entered = events
            .iter()
            .rposition(|event| {
                matches!(
                    event,
                    Event::Enter {
                        zone: ReserveZone::Hand,
                        cards,
                        ..
                    } if cards.truth.contains(&played)
                )
            })
            .expect("the played card was in the hand");
        assert!(entered < banish, "gseed {gseed}: drawn after the banish");
        assert!(
            events.iter().all(|event| !matches!(
                event,
                Event::Leave { to: LeaveTo::Banished, cards, .. } if cards.truth.contains(&played)
            )),
            "gseed {gseed}: banished and played"
        );
    }
}

/// 結果を隠す選択肢で手札に加えたカードは、公開になる前の候補でも、選ばれたどちらかのキーワードを持つ [rule:visible.random-option-hidden]。
#[test]
fn a_hidden_option_gives_the_added_card_one_of_its_keywords_before_it_is_public() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[PRIVATE_OPTION_SPELL, 1, 2],
        &[3, 3, 3],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, PRIVATE_OPTION_SPELL);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for gseed in 0..16u64 {
        let candidate = generate(&db, &knowledge, &prior, gseed).expect("candidate");
        let token = candidate
            .game
            .player(Seat::Second)
            .hand
            .iter()
            .find(|h| h.card() == CardId::new(ADDED_TOKEN))
            .expect("the added token is in the candidate's hand");
        let bane = token.state().keywords.contains(Keywords::BANE);
        let ward = token.state().keywords.contains(Keywords::WARD);
        assert_ne!(
            bane,
            ward,
            "gseed {gseed}: exactly one keyword: {:?}",
            token.state().keywords
        );
    }
}

/// 観測者が選択肢の持ち主なら、選ばれた結果は知識にあるので、候補はそのキーワードを持つ [rule:visible.random-option-hidden]。
#[test]
fn the_owner_knows_the_hidden_option_in_its_candidate() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[PRIVATE_OPTION_SPELL, 1, 2],
        &[3, 3, 3],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, PRIVATE_OPTION_SPELL);
    let keywords = game
        .player(Seat::Second)
        .hand
        .iter()
        .find(|h| h.card() == CardId::new(ADDED_TOKEN))
        .expect("the added token is in hand")
        .state()
        .keywords;
    let knowledge = PlayerKnowledge::observe(&game, Seat::Second).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::Second).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for gseed in 0..8u64 {
        let candidate = generate(&db, &knowledge, &prior, gseed).expect("candidate");
        let token = candidate
            .game
            .player(Seat::Second)
            .hand
            .iter()
            .find(|h| h.card() == CardId::new(ADDED_TOKEN))
            .expect("the token is in the candidate's hand");
        assert_eq!(token.state().keywords, keywords, "gseed {gseed}");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "gseed {gseed}: {report:?}");
    }
}

/// 結果を隠す選択肢でキーワードを持ったカードが場に出て公開になった後は、候補はそのキーワードを持ち、検査が通る [rule:visible.random-option-hidden]。
#[test]
fn a_hidden_option_matches_the_public_keyword_after_the_card_is_played() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[PRIVATE_OPTION_SPELL, 1, 2],
        &[3, 3, 3],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, PRIVATE_OPTION_SPELL);
    play(&mut game, &db, Seat::Second, ADDED_TOKEN);
    let public = game
        .player(Seat::Second)
        .board
        .iter()
        .find(|u| u.card == CardId::new(ADDED_TOKEN))
        .expect("the token is on the board")
        .keywords;
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for gseed in 0..8u64 {
        let candidate = generate(&db, &knowledge, &prior, gseed).expect("candidate");
        let unit = candidate
            .game
            .player(Seat::Second)
            .board
            .iter()
            .find(|u| u.card == CardId::new(ADDED_TOKEN))
            .expect("the token is on the candidate's board");
        assert_eq!(unit.keywords, public, "gseed {gseed}");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "gseed {gseed}: {report:?}");
    }
}

/// 結果を隠す選択肢の一覧の直前にある、当て先のまとまりの見え方。
fn group_before_the_option(knowledge: &PlayerKnowledge) -> Reveal<Vec<InstanceId>> {
    let events = knowledge.events();
    let at = events
        .iter()
        .position(|event| matches!(event, KnowledgeEvent::HiddenOptions { .. }))
        .expect("the option list");
    match at.checked_sub(1).map(|before| &events[before]) {
        Some(KnowledgeEvent::Gathered { cards, .. }) => cards.clone(),
        other => panic!("no group before the option list: {other:?}"),
    }
}
/// 手札にある `card` のカードのキーワード（並びは手札の順）。
fn hand_keywords(game: &Game, seat: Seat, card: u32) -> Vec<Keywords> {
    game.player(seat)
        .hand
        .iter()
        .filter(|h| h.card() == CardId::new(card))
        .map(|h| h.state().keywords)
        .collect()
}

/// 【必殺】か【守護】のどちらか一方だけを持つ。
fn exactly_one(keywords: Keywords) -> bool {
    keywords.contains(Keywords::BANE) != keywords.contains(Keywords::WARD)
}

/// 真の仮説が検査を通ることを確かめる。
fn truth_passes(db: &CardDb, game: &Game) -> Hypothesis {
    let knowledge = PlayerKnowledge::observe(game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(game, Seat::First).expect("sealed");
    let report = check(db, &knowledge, &truth);
    assert!(report.passed(), "{report:?}");
    truth
}

/// 結果を隠す選択肢の段の後ろに、`Zone` の当て先で変化を1つ足した仮説。
fn with_one_more_option_change(truth: &Hypothesis, op: &ReserveMutation) -> Hypothesis {
    let mut completed = Trace::new();
    for event in truth.completed.events() {
        let hidden = matches!(event, Event::HiddenOptions { owner, .. } if *owner == Seat::Second);
        completed.push(event.clone());
        if hidden {
            completed.push(Event::Private {
                owner: Seat::Second,
                event: Box::new(Event::Mutate {
                    at: Selector::Zone {
                        seat: Seat::Second,
                        zone: ReserveZone::Hand,
                        filter: Box::new(CardFilter::ANY),
                        narrow: Narrow::All,
                    },
                    op: op.clone(),
                }),
            });
        }
    }
    Hypothesis {
        opponent_deck: truth.opponent_deck.clone(),
        completed,
    }
}

/// 結果を隠す選択肢の変化の当て先を、まとまりの1枚目だけにした仮説。
fn with_only_the_first_added(truth: &Hypothesis) -> Hypothesis {
    let mut completed = Trace::new();
    for event in truth.completed.events() {
        if let Event::Private {
            owner,
            event: inner,
        } = event
            && let Event::Mutate {
                at: Selector::Group(group),
                op,
            } = &**inner
        {
            completed.push(Event::Private {
                owner: *owner,
                event: Box::new(Event::Mutate {
                    at: Selector::Element {
                        group: *group,
                        index: 0,
                    },
                    op: op.clone(),
                }),
            });
            continue;
        }
        completed.push(event.clone());
    }
    Hypothesis {
        opponent_deck: truth.opponent_deck.clone(),
        completed,
    }
}

/// 手札があふれて当て先のカードが燃えたときは、前に加えたカードに変化が付かず、真の仮説が検査を通る [rule:visible.random-option-hidden] [rule:zones.hand-limit]。
#[test]
fn a_hidden_option_whose_added_card_burned_changes_no_card() {
    let db = db();
    // 後攻の手札を、アミュレットのターン終了時の「加える」で燃える枚数にする。
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[
            ADD_TOKEN_SPELL,
            END_OPTION_AMULET,
            ADD_TWO_SPELL,
            1,
            1,
            2,
            2,
            2,
        ],
        &[3, 3, 3],
        1,
    );
    end_turn(&mut game, &db);
    // 前の能力で加えたカード。隠れた選択肢の当て先にしてはいけない。
    play(&mut game, &db, Seat::Second, ADD_TOKEN_SPELL);
    play(&mut game, &db, Seat::Second, END_OPTION_AMULET);
    play(&mut game, &db, Seat::Second, ADD_TWO_SPELL);
    end_turn(&mut game, &db);
    assert_eq!(
        game.player(Seat::Second).hand.len(),
        9,
        "the next add burns"
    );
    assert!(
        hand_keywords(&game, Seat::Second, ADDED_TOKEN)
            .iter()
            .all(|keywords| *keywords == Keywords::NONE),
        "the burned option gives no keyword"
    );
    let truth = truth_passes(&db, &game);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    // 当て先が空の段に変化を足した仮説は落ちる。
    let wrong =
        with_one_more_option_change(&truth, &ReserveMutation::GrantKeywords(Keywords::BANE));
    let report = check(&db, &knowledge, &wrong);
    assert!(
        report
            .failures
            .iter()
            .any(|finding| finding.kind == CheckKind::HiddenOption),
        "{report:?}"
    );
    // 候補も、前に加えたカードにキーワードを与えない。
    let prior = KnownList::new(truth.opponent_deck.clone());
    for gseed in 0..8u64 {
        let candidate = generate(&db, &knowledge, &prior, gseed).expect("candidate");
        assert!(
            hand_keywords(&candidate.game, Seat::Second, ADDED_TOKEN)
                .iter()
                .all(|keywords| *keywords == Keywords::NONE),
            "gseed {gseed}"
        );
    }
}

/// 手札に2枚加える隠れた選択肢は、選んだ変化を2枚とも与える。
/// 真の仮説が検査を通り、1枚にしか付けない仮説は落ちる [rule:visible.random-option-hidden]。
#[test]
fn a_hidden_option_that_adds_two_cards_changes_both() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[DOUBLE_OPTION_SPELL, 1, 2],
        &[3, 3, 3],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, DOUBLE_OPTION_SPELL);
    let keywords = hand_keywords(&game, Seat::Second, ADDED_TOKEN);
    assert_eq!(keywords.len(), 2, "the spell adds two tokens");
    assert_eq!(
        keywords[0], keywords[1],
        "both tokens get the chosen option"
    );
    assert!(exactly_one(keywords[0]));
    let truth = truth_passes(&db, &game);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    // 名前を名指しして加えたカードなので、選択肢の直前のまとまりの個体も両者が知る [rule:visible.named-add]。
    let gathered = match group_before_the_option(&knowledge) {
        Reveal::Known(ids) => ids,
        Reveal::Hidden => panic!("the observer knows the group of the added tokens"),
    };
    assert_eq!(gathered.len(), 2, "{gathered:?}");
    // 1枚にしか付けない仮説は落ちる。
    let wrong = with_only_the_first_added(&truth);
    let report = check(&db, &knowledge, &wrong);
    assert!(
        report
            .failures
            .iter()
            .any(|finding| finding.kind == CheckKind::HiddenOption),
        "{report:?}"
    );
    // 候補も2枚とも変える。
    let prior = KnownList::new(truth.opponent_deck.clone());
    for gseed in 0..8u64 {
        let candidate = generate(&db, &knowledge, &prior, gseed).expect("candidate");
        let keywords = hand_keywords(&candidate.game, Seat::Second, ADDED_TOKEN);
        assert_eq!(keywords.len(), 2, "gseed {gseed}");
        assert_eq!(
            keywords[0], keywords[1],
            "gseed {gseed}: the candidate changes both"
        );
        assert!(exactly_one(keywords[0]), "gseed {gseed}");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "gseed {gseed}: {report:?}");
    }
}

/// 前の能力で加えたカードが手札に残っていても、後の隠れた選択肢の当て先は、後の能力が引いたカードだけ [rule:visible.random-option-hidden] [rule:referent.same-sentence]。
#[test]
fn a_hidden_option_after_another_add_targets_only_the_new_card() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[PRIVATE_OPTION_SPELL, DRAW_OPTION_SPELL, 1, 2],
        &[3, 3, 3],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, PRIVATE_OPTION_SPELL);
    let token = hand_keywords(&game, Seat::Second, ADDED_TOKEN);
    assert_eq!(token.len(), 1);
    assert!(exactly_one(token[0]));
    play(&mut game, &db, Seat::Second, DRAW_OPTION_SPELL);
    // 引いたカードは手札の最後に加わる。
    let drawn = game
        .player(Seat::Second)
        .hand
        .last()
        .expect("the drawn card")
        .clone();
    assert_ne!(drawn.card(), CardId::new(ADDED_TOKEN));
    assert!(
        exactly_one(drawn.state().keywords),
        "the drawn card gets the option"
    );
    assert_eq!(
        hand_keywords(&game, Seat::Second, ADDED_TOKEN),
        token,
        "the earlier card keeps its keyword"
    );
    let truth = truth_passes(&db, &game);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for gseed in 0..8u64 {
        let candidate = generate(&db, &knowledge, &prior, gseed).expect("candidate");
        let token = hand_keywords(&candidate.game, Seat::Second, ADDED_TOKEN);
        assert_eq!(token.len(), 1, "gseed {gseed}");
        assert!(
            exactly_one(token[0]),
            "gseed {gseed}: only the first option changes the earlier card"
        );
        let drawn = candidate
            .game
            .player(Seat::Second)
            .hand
            .last()
            .expect("the drawn card")
            .clone();
        assert_ne!(drawn.card(), CardId::new(ADDED_TOKEN), "gseed {gseed}");
        assert!(
            exactly_one(drawn.state().keywords),
            "gseed {gseed}: the drawn card gets the option"
        );
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "gseed {gseed}: {report:?}");
    }
}

/// 引いたカードを当て先にする隠れた選択肢でも、真の仮説が検査を通る [rule:visible.random-option-hidden]。
#[test]
fn a_hidden_option_can_change_a_drawn_card() {
    let db = db();
    let mut game = world(&db, &[], &[1; 6], &[DRAW_OPTION_SPELL, 1, 2], &[3, 3, 3], 1);
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, DRAW_OPTION_SPELL);
    let drawn = game
        .player(Seat::Second)
        .hand
        .last()
        .expect("the drawn card")
        .clone();
    assert_ne!(drawn.card(), CardId::new(ADDED_TOKEN));
    assert!(
        exactly_one(drawn.state().keywords),
        "the drawn card gets the option"
    );
    let truth = truth_passes(&db, &game);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    // 引いたカードの個体は観測者に分からないので、まとまりの値も隠れる [rule:visible.private-add]。
    assert!(
        matches!(group_before_the_option(&knowledge), Reveal::Hidden),
        "the drawn card is hidden from the observer"
    );
    let prior = KnownList::new(truth.opponent_deck.clone());
    for gseed in 0..8u64 {
        let candidate = generate(&db, &knowledge, &prior, gseed).expect("candidate");
        let drawn = candidate
            .game
            .player(Seat::Second)
            .hand
            .last()
            .expect("the drawn card")
            .clone();
        assert!(
            exactly_one(drawn.state().keywords),
            "gseed {gseed}: the drawn card gets the option"
        );
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "gseed {gseed}: {report:?}");
    }
}

/// 「それ」は同じ文が引いた札だけを指す [rule:referent.same-sentence]。別の能力が続けて引いた札は、候補でも変わらない。
#[test]
fn a_change_to_a_drawn_card_leaves_the_card_another_ability_drew() {
    let db = db();
    let mut game = world(&db, &[], &[1; 6], &[TWO_DRAWS_SPELL, 1, 2], &[2; 6], 1);
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, TWO_DRAWS_SPELL);
    let discounted = |game: &Game| -> Vec<bool> {
        let hand = &game.player(Seat::Second).hand;
        hand.iter()
            .skip(hand.len() - 2)
            .map(|card| card.cost(db.get(card.card())) < db.get(card.card()).cost)
            .collect()
    };
    assert_eq!(discounted(&game), [false, true]);
    let truth = truth_passes(&db, &game);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for gseed in 0..8u64 {
        let candidate = generate(&db, &knowledge, &prior, gseed).expect("candidate");
        assert_eq!(discounted(&candidate.game), [false, true], "gseed {gseed}");
    }
    // 引いた2枚とも「それ」だったことにした仮説は、検査器が落とす。
    let mut completed = Trace::new();
    let mut drawn = Vec::new();
    for event in truth.completed.events() {
        let mut event = event.clone();
        match &mut event {
            Event::Enter { cards, .. } => drawn.extend(cards.truth.iter().copied()),
            Event::Gathered { cards, .. } => cards.truth = drawn[drawn.len() - 2..].to_vec(),
            _ => {}
        }
        completed.push(event);
    }
    let wrong = Hypothesis {
        opponent_deck: truth.opponent_deck,
        completed,
    };
    let report = check(&db, &knowledge, &wrong);
    assert!(
        report
            .failures
            .iter()
            .any(|finding| finding.kind == CheckKind::AddedGroup),
        "{report:?}"
    );
}

/// 引いたフォロワーを場に出す効果が何も出さなかったなら、引いたのはフォロワーでない [rule:draw.summon-drawn]。
#[test]
fn a_drawn_card_that_was_not_put_on_the_board_is_not_a_follower() {
    let db = db();
    let deck = [CHEAP, CHEAP, CHEAP, CHEAP, TWO_DRAWS_SPELL, CHEAP];
    let mut game = world(&db, &[], &[1; 6], &[DRAW_AND_PUT_SPELL, CHEAP], &deck, 1);
    end_turn_with(&mut game, &db, draw_values(Seat::Second, &[CHEAP], &[]));
    play_with(
        &mut game,
        &db,
        Seat::Second,
        DRAW_AND_PUT_SPELL,
        draw_values(Seat::Second, &[TWO_DRAWS_SPELL], &[]),
    );
    assert!(game.player(Seat::Second).board.is_empty());
    let truth = truth_passes(&db, &game);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let prior = KnownList::new(truth.opponent_deck.clone());
    let last = |game: &Game| {
        let hand = &game.player(Seat::Second).hand;
        hand.iter().last().expect("the drawn card").card()
    };
    for seed in 0..20 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        assert_eq!(
            last(&candidate.game),
            CardId::new(TWO_DRAWS_SPELL),
            "seed {seed}"
        );
    }
    // 引いたカードをデッキのフォロワーと入れ替えた仮説は、検査器が落とす。
    let drawn = truth
        .completed
        .events()
        .filter_map(|event| match event {
            Event::Gathered { cards, .. } => cards.truth.first().copied(),
            _ => None,
        })
        .next_back()
        .expect("the drawn card");
    let mut completed = Trace::new();
    for event in truth.completed.events() {
        let mut event = event.clone();
        if let Event::Enter {
            source: cardsim_core::EnterSource::Initial { card },
            cards,
            ..
        } = &mut event
            && cards.truth == [drawn]
        {
            card.truth = CardId::new(CHEAP);
        }
        completed.push(event);
    }
    let wrong = Hypothesis {
        opponent_deck: truth.opponent_deck,
        completed,
    };
    let report = check(&db, &knowledge, &wrong);
    assert!(
        report
            .failures
            .iter()
            .any(|finding| finding.kind == CheckKind::PutFromGroup),
        "{report:?}"
    );
}

/// 山札から消滅した枚数が見えたら、それまでの引きはその枚数が残る引き方になる [rule:visible.counts]。
#[test]
fn draws_leave_the_deck_with_the_banished_count() {
    let db = db();
    let deck = [
        BIG, BIG, BIG, BIG, BIG, BIG, CHEAP, CHEAP, CHEAP, CHEAP, CHEAP, CHEAP,
    ];
    let mut game = world(&db, &[], &[1; 12], &[CROSS_ZONE_SPELL, 1], &deck, 1);
    for _ in 0..4 {
        end_turn_with(&mut game, &db, draw_values(Seat::Second, &[BIG], &[]));
        end_turn(&mut game, &db);
    }
    end_turn_with(&mut game, &db, draw_values(Seat::Second, &[BIG], &[]));
    play(&mut game, &db, Seat::Second, CROSS_ZONE_SPELL);
    let truth = truth_passes(&db, &game);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let prior = KnownList::new(truth.opponent_deck);
    let restarts: usize = (0..20)
        .map(|seed| {
            generate(&db, &knowledge, &prior, seed)
                .expect("candidate")
                .restarts
        })
        .sum();
    // 枚数を見ずに引くと、5枚とも大きい札になるのは132回に1回。
    assert!(restarts < 40, "{restarts} restarts for 20 candidates");
}

/// 引いてすぐ場に出たのは、引いた札 [rule:draw.summon-drawn]。手札の同じ種類の札ではない。
#[test]
fn a_card_put_from_the_drawn_cards_is_the_drawn_one() {
    let db = db();
    let hand = [DRAW_AND_PUT_SPELL, CHEAP, BLANK_SPELL];
    let deck = [CHEAP, BLANK_SPELL, BLANK_SPELL, BLANK_SPELL, BLANK_SPELL];
    let mut game = world(&db, &[], &[1; 6], &hand, &deck, 1);
    end_turn_with(
        &mut game,
        &db,
        draw_values(Seat::Second, &[BLANK_SPELL], &[]),
    );
    play_with(
        &mut game,
        &db,
        Seat::Second,
        DRAW_AND_PUT_SPELL,
        draw_values(Seat::Second, &[CHEAP], &[]),
    );
    assert_eq!(game.player(Seat::Second).board.len(), 1);
    let truth = truth_passes(&db, &game);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let prior = KnownList::new(truth.opponent_deck.clone());
    // 引いた札と、場に出た札。
    let put = |trace: &Trace| {
        let mut drawn = None;
        let mut left = None;
        for event in trace.events() {
            match event {
                Event::Gathered { cards, .. } => drawn = cards.truth.first().copied(),
                Event::Leave {
                    to: LeaveTo::Board(_),
                    cards,
                    ..
                } => left = cards.truth.first().copied(),
                _ => {}
            }
        }
        (drawn.expect("a drawn card"), left.expect("a put card"))
    };
    let mut restarts = 0;
    for seed in 0..20 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let (drawn, left) = put(&candidate.hypothesis.completed);
        assert_eq!(drawn, left, "seed {seed}");
        restarts += candidate.restarts;
    }
    assert_eq!(
        restarts, 0,
        "the draw is planned from the card that was put"
    );
    // 手札にあった同じ種類の札を出したことにした仮説は、検査器が落とす。
    let (drawn, _) = put(&truth.completed);
    let other = truth
        .completed
        .events()
        .find_map(|event| match event {
            Event::Enter {
                source: cardsim_core::EnterSource::Initial { card },
                cards,
                ..
            } if card.truth == CardId::new(CHEAP) && cards.truth != [drawn] => {
                cards.truth.first().copied()
            }
            _ => None,
        })
        .expect("another card of the kind");
    let mut completed = Trace::new();
    for event in truth.completed.events() {
        let mut event = event.clone();
        match &mut event {
            Event::Leave {
                to: LeaveTo::Board(_),
                cards,
                ..
            } => cards.truth = vec![other],
            Event::Rekey { from, .. } if from.truth == drawn => from.truth = other,
            _ => {}
        }
        completed.push(event);
    }
    let wrong = Hypothesis {
        opponent_deck: truth.opponent_deck,
        completed,
    };
    let report = check(&db, &knowledge, &wrong);
    assert!(
        report
            .failures
            .iter()
            .any(|finding| finding.kind == CheckKind::PutFromGroup),
        "{report:?}"
    );
}

/// 知識が空でないと見ているまとまりを、仮説が空にして変化を落とすと、検査器は落とす [rule:visible.random-option-hidden]。
#[test]
fn a_hypothesis_that_empties_a_non_empty_group_is_rejected() {
    let db = db();
    let mut game = world(&db, &[], &[1; 6], &[DRAW_OPTION_SPELL, 1, 2], &[3, 3, 3], 1);
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, DRAW_OPTION_SPELL);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    // 引いたカードのまとまりを空にし、隠れた選択肢の変化も落とす。観測者にはどちらも同じ見え方になる。
    let mut completed = Trace::new();
    for event in truth.completed.events() {
        if let Event::Gathered { group, from, .. } = event {
            completed.push(Event::Gathered {
                group: *group,
                cards: Latent::new(Vec::new(), SeatSet::of(Seat::Second)),
                from: from.clone(),
            });
            continue;
        }
        if let Event::Private { event, .. } = event
            && matches!(**event, Event::Mutate { .. })
        {
            continue;
        }
        completed.push(event.clone());
    }
    let hypothesis = Hypothesis {
        opponent_deck: truth.opponent_deck,
        completed,
    };
    let report = check(&db, &knowledge, &hypothesis);
    assert!(
        report
            .failures
            .iter()
            .any(|finding| finding.kind == CheckKind::HiddenOption),
        "{report:?}"
    );
}

/// 初期の手札の個体を当て先にした仮説は、検査器が落とす。
/// 当て先にできるのは、加えた・引いた・コピーした出どころで手札に入った個体だけ [rule:visible.random-option-hidden]。
#[test]
fn a_hypothesis_that_targets_an_initial_hand_card_is_rejected() {
    let db = db();
    let mut game = world(&db, &[], &[1; 6], &[DRAW_OPTION_SPELL, 1, 2], &[3, 3, 3], 1);
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, DRAW_OPTION_SPELL);
    // 引いたカードのまとまりを、初期の手札にあったカード（出どころが `Initial`）に付け替える。
    let initial = game
        .player(Seat::Second)
        .hand
        .iter()
        .find(|h| h.card() == CardId::new(1))
        .expect("an initial hand card")
        .id;
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let mut last_group = None;
    for event in truth.completed.events() {
        if let Event::Gathered { group, .. } = event {
            last_group = Some(*group);
        }
    }
    let last_group = last_group.expect("the option gathers a group");
    let mut completed = Trace::new();
    for event in truth.completed.events() {
        if let Event::Gathered { group, from, .. } = event
            && *group == last_group
        {
            completed.push(Event::Gathered {
                group: *group,
                cards: Latent::new(vec![initial], SeatSet::of(Seat::Second)),
                from: from.clone(),
            });
            continue;
        }
        completed.push(event.clone());
    }
    let hypothesis = Hypothesis {
        opponent_deck: truth.opponent_deck.clone(),
        completed,
    };
    let report = check(&db, &knowledge, &hypothesis);
    assert!(
        report
            .failures
            .iter()
            .any(|finding| finding.kind == CheckKind::HiddenOption),
        "{report:?}"
    );
    // 初期の手札の個体をまとまりに混ぜ、変化を加えたカードだけに当てた仮説も落とす。
    let drawn = game
        .player(Seat::Second)
        .hand
        .iter()
        .find(|h| h.card() == CardId::new(3))
        .expect("the drawn card")
        .id;
    let mut mixed = Trace::new();
    for event in truth.completed.events() {
        if let Event::Gathered { group, from, .. } = event
            && *group == last_group
        {
            mixed.push(Event::Gathered {
                group: *group,
                cards: Latent::new(vec![drawn, initial], SeatSet::of(Seat::Second)),
                from: from.clone(),
            });
            continue;
        }
        if let Event::Private {
            owner,
            event: inner,
        } = event
            && let Event::Mutate {
                at: Selector::Group(group),
                op,
            } = &**inner
            && *group == last_group
        {
            mixed.push(Event::Private {
                owner: *owner,
                event: Box::new(Event::Mutate {
                    at: Selector::Element {
                        group: *group,
                        index: 0,
                    },
                    op: op.clone(),
                }),
            });
            continue;
        }
        mixed.push(event.clone());
    }
    let hypothesis = Hypothesis {
        opponent_deck: truth.opponent_deck.clone(),
        completed: mixed,
    };
    let report = check(&db, &knowledge, &hypothesis);
    assert!(
        report
            .failures
            .iter()
            .any(|finding| finding.kind == CheckKind::HiddenOption),
        "{report:?}"
    );
}

/// 同じ文に結果を隠す選択肢が2つあると、2つ目も同じまとまりを読む。
/// 真の仮説と候補が検査を通る [rule:visible.random-option-hidden] [rule:referent.same-sentence]。
#[test]
fn a_second_hidden_option_in_the_same_sentence_reads_the_same_group() {
    let db = db();
    let mut game = world(&db, &[], &[1; 6], &[TWO_OPTION_SPELL, 1, 2], &[3, 3, 3], 1);
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, TWO_OPTION_SPELL);
    let token = game
        .player(Seat::Second)
        .hand
        .iter()
        .find(|h| h.card() == CardId::new(ADDED_TOKEN))
        .expect("the added token")
        .clone();
    assert!(exactly_one(token.state().keywords), "{:?}", token.state());
    assert!(
        token.state().atk_mod == 1 || token.state().atk_mod == 2,
        "{:?}",
        token.state()
    );
    let truth = truth_passes(&db, &game);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for gseed in 0..8u64 {
        let candidate = generate(&db, &knowledge, &prior, gseed).expect("candidate");
        let token = candidate
            .game
            .player(Seat::Second)
            .hand
            .iter()
            .find(|h| h.card() == CardId::new(ADDED_TOKEN))
            .expect("the token in the candidate's hand");
        assert!(exactly_one(token.state().keywords), "gseed {gseed}");
        assert!(
            token.state().atk_mod == 1 || token.state().atk_mod == 2,
            "gseed {gseed}: {:?}",
            token.state()
        );
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "gseed {gseed}: {report:?}");
    }
}

/// 手札で付与されたテキストは全候補で同じ。候補の公開の盤面は観測と一致する [rule:copy.steal-reveals]。
#[test]
fn hand_granted_texts_are_the_same_in_every_candidate() {
    let db = db();
    let hand = [HAND_OTHER_GRANT_SPELL, HAND_GRANT_SPELL, FAT, HEAVY];
    let mut game = world(&db, &[1, 2, 3], &[1; 6], &hand, &[3, 3, 3], 1);
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, HAND_OTHER_GRANT_SPELL);
    let index = hand_index(&game, Seat::Second, FAT);
    choose_hand(&mut game, &db, index);
    play(&mut game, &db, Seat::Second, HAND_GRANT_SPELL);
    let index = hand_index(&game, Seat::Second, FAT);
    choose_hand(&mut game, &db, index);
    play(&mut game, &db, Seat::Second, FAT);
    let expected = vec![
        (CardId::new(HAND_OTHER_GRANT_SPELL), 1),
        (CardId::new(HAND_GRANT_SPELL), 1),
    ];
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    assert_eq!(
        knowledge.board().players[Seat::Second.index()].board[0].granted,
        expected
    );
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 0..40u64 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("a candidate");
        let (board, _) = PublicBoard::from_game(&candidate.game, Seat::First);
        assert_eq!(
            board.players[Seat::Second.index()].board[0].granted,
            expected,
            "seed {seed}"
        );
        assert_eq!(
            candidate.game.player(Seat::Second).board[0].granted,
            expected,
            "seed {seed}"
        );
        assert_eq!(&board, knowledge.board(), "seed {seed}");
    }
}

/// 登場時に公開された2回分の付与を、手札に残った別のフォロワーに割り振らない。
#[test]
fn a_hand_grant_stays_on_the_follower_that_enters_the_board() {
    let db = db();
    let hand = [HAND_GRANT_SPELL, HAND_GRANT_SPELL, FAT, HEAVY];
    let mut game = world(&db, &[1, 2, 3], &[1; 6], &hand, &[3, 3, 3], 1);
    end_turn(&mut game, &db);
    for _ in 0..2 {
        play(&mut game, &db, Seat::Second, HAND_GRANT_SPELL);
        let index = hand_index(&game, Seat::Second, FAT);
        choose_hand(&mut game, &db, index);
    }
    play(&mut game, &db, Seat::Second, FAT);
    let expected = vec![
        (CardId::new(HAND_GRANT_SPELL), 1),
        (CardId::new(HAND_GRANT_SPELL), 1),
    ];
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 0..40u64 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("a candidate");
        for card in &candidate.game.player(Seat::Second).hand {
            assert!(
                card.granted().is_empty(),
                "seed {seed}: {:?}",
                card.granted()
            );
        }
        let board = &candidate.game.player(Seat::Second).board;
        assert_eq!(board.len(), 1);
        assert_eq!(board[0].card, CardId::new(FAT));
        assert_eq!(board[0].granted, expected, "seed {seed}");
        assert_eq!(board[0].hand_granted, 2, "seed {seed}");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "seed {seed}: {report:?}");
    }
}

/// 後攻が手札のフォロワー2枚に同じ能力を付与して両方を場に出した盤面。
/// 付与先の選び方は見えないので、合う経歴に当たるまで何度もやり直す。
fn shared_hand_grant_game(db: &CardDb) -> Game {
    let hand = [
        HAND_GRANT_SPELL,
        HAND_GRANT_SPELL,
        HAND_GRANT_SPELL,
        HAND_OTHER_GRANT_SPELL,
        FAT,
        HEAVY,
        1,
    ];
    let mut game = world(db, &[1, 2, 3], &[1; 6], &hand, &[3, 3, 3], 1);
    end_turn(&mut game, db);
    for (spell, follower) in [
        (HAND_GRANT_SPELL, FAT),
        (HAND_GRANT_SPELL, HEAVY),
        (HAND_OTHER_GRANT_SPELL, HEAVY),
        (HAND_GRANT_SPELL, FAT),
    ] {
        play(&mut game, db, Seat::Second, spell);
        let index = hand_index(&game, Seat::Second, follower);
        choose_hand(&mut game, db, index);
    }
    play(&mut game, db, Seat::Second, FAT);
    play(&mut game, db, Seat::Second, HEAVY);
    game
}

/// 複数の個体が同じ能力を付与されて場に出ても、候補の付与内容が登場時の公開情報と一致する。
#[test]
fn followers_sharing_a_hand_grant_get_the_published_texts() {
    let db = db();
    let game = shared_hand_grant_game(&db);
    assert_eq!(
        game.player(Seat::Second).board[1].granted,
        [
            (CardId::new(HAND_GRANT_SPELL), 1),
            (CardId::new(HAND_OTHER_GRANT_SPELL), 1),
        ]
    );
    let fat_granted = vec![
        (CardId::new(HAND_GRANT_SPELL), 1),
        (CardId::new(HAND_GRANT_SPELL), 1),
    ];
    let heavy_granted = vec![
        (CardId::new(HAND_GRANT_SPELL), 1),
        (CardId::new(HAND_OTHER_GRANT_SPELL), 1),
    ];
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for candidate in walked_within_limit(&db, &knowledge, &prior) {
        let board = &candidate.game.player(Seat::Second).board;
        assert_eq!(board.len(), 2);
        assert_eq!(board[0].card, CardId::new(FAT));
        assert_eq!(board[0].granted, fat_granted);
        assert_eq!(board[1].card, CardId::new(HEAVY));
        assert_eq!(board[1].granted, heavy_granted);
        for card in &candidate.game.player(Seat::Second).hand {
            assert!(card.granted().is_empty(), "{:?}", card.granted());
        }
    }
}

/// 付与先が後で捨てられた場合も、候補の付与内容が公開情報と一致する。
#[test]
fn a_hand_grant_to_a_follower_discarded_later_keeps_the_published_texts() {
    let db = db();
    let hand = [
        HAND_GRANT_SPELL,
        DISCARD_CHOICE_SPELL,
        HAND_GRANT_SPELL,
        FAT,
        HEAVY,
    ];
    let mut game = world(
        &db,
        &[1, 2, 3],
        &[1; 6],
        &hand,
        &[BLANK_SPELL, BLANK_SPELL, BLANK_SPELL],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, HAND_GRANT_SPELL);
    let index = hand_index(&game, Seat::Second, HEAVY);
    choose_hand(&mut game, &db, index);
    play(&mut game, &db, Seat::Second, DISCARD_CHOICE_SPELL);
    let index = hand_index(&game, Seat::Second, HEAVY);
    choose_hand(&mut game, &db, index);
    play(&mut game, &db, Seat::Second, HAND_GRANT_SPELL);
    let index = hand_index(&game, Seat::Second, FAT);
    choose_hand(&mut game, &db, index);
    play(&mut game, &db, Seat::Second, FAT);
    let expected = vec![(CardId::new(HAND_GRANT_SPELL), 1)];
    assert_eq!(game.player(Seat::Second).board[0].granted, expected);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 0..40u64 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("a candidate");
        let board = &candidate.game.player(Seat::Second).board;
        assert_eq!(board.len(), 1);
        assert_eq!(board[0].card, CardId::new(FAT));
        assert_eq!(board[0].granted, expected, "seed {seed}");
        assert_eq!(board[0].hand_granted, 1, "seed {seed}");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "seed {seed}: {report:?}");
    }
}

/// 隠れて捨てられた札は、捨てられたときの能力が働かなかった札 [rule:discard.hidden]。
/// 働いた札は名指されるので、残りの隠れた札とは別に合わせる。
#[test]
fn a_hidden_discard_is_never_a_card_that_works_when_discarded() {
    let db = db();
    for hand in [
        [DISCARD_CHOICE_SPELL, 1, LOUD_SPELL, 2],
        [DISCARD_EXCEPT_FAT_SPELL, 1, LOUD_SPELL, FAT],
    ] {
        let mut game = world(
            &db,
            &[],
            &[1; 6],
            &hand,
            &[LOUD_SPELL, LOUD_SPELL, LOUD_SPELL, LOUD_SPELL, 3],
            1,
        );
        end_turn(&mut game, &db);
        play(&mut game, &db, Seat::Second, hand[0]);
        if hand[0] == DISCARD_CHOICE_SPELL {
            let index = hand_index(&game, Seat::Second, 1);
            choose_hand(&mut game, &db, index);
        }
        let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
        let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
        assert!(check(&db, &knowledge, &truth).passed());
        let prior = KnownList::new(truth.opponent_deck.clone());
        for seed in 0..40u64 {
            let candidate = generate(&db, &knowledge, &prior, seed).expect("a candidate");
            for event in candidate.hypothesis.completed.events() {
                if let Event::Leave {
                    to: LeaveTo::Cemetery,
                    kinds,
                    ..
                } = event
                    && kinds.known_to != cardsim_core::SeatSet::ALL
                {
                    assert!(
                        !kinds.truth.contains(&CardId::new(LOUD_SPELL)),
                        "seed {seed}: a card that works was discarded in silence"
                    );
                }
            }
            let report = check(&db, &knowledge, &candidate.hypothesis);
            assert!(report.passed(), "seed {seed}: {report:?}");
        }
    }
}

/// 名指したカードだけを残して捨てたら、手札に残った札はそのカードだと相手にも分かる [rule:visible.counts]。
#[test]
fn cards_left_by_a_discard_of_all_others_are_the_kept_card() {
    let db = db();
    let hand = [DISCARD_EXCEPT_FAT_SPELL, 1, FAT, 2, FAT];
    let mut game = world(&db, &[], &[1; 6], &hand, &[3, 4, 5, 6, FAT, HEAVY], 1);
    let values = next_draw_value(&game, Seat::Second, 3);
    end_turn_with(&mut game, &db, values);
    play(&mut game, &db, Seat::Second, DISCARD_EXCEPT_FAT_SPELL);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 0..40u64 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("a candidate");
        let left: Vec<CardId> = candidate
            .game
            .player(Seat::Second)
            .hand
            .iter()
            .map(cardsim_core::ReserveCard::card)
            .collect();
        assert_eq!(left, [CardId::new(FAT); 2], "seed {seed}");
    }
}

/// 捨てるとなくなるので、後でプレイする札は、手札をすべて捨てた後の引きで引いたことにする。
/// 捨てる前に引いた候補は後で行き詰まるので、やり直しの回数で確かめる。初手の配り方によるやり直しは残る。
#[test]
fn a_named_card_played_after_a_whole_discard_is_drawn_after_it() {
    let db = db();
    let hand = [
        REPLACE_DECK_SPELL,
        DRAW_SPELL,
        DRAW_SPELL,
        DISCARD_EXCEPT_FAT_SPELL,
        FAT,
        1,
    ];
    let mut game = world(&db, &[], &[1; 6], &hand, &[2, 3, 4, 5], 1);
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, REPLACE_DECK_SPELL);
    for _ in 0..2 {
        let values = next_draw_value(&game, Seat::Second, BLANK_SPELL);
        play_with(&mut game, &db, Seat::Second, DRAW_SPELL, values);
    }
    play(&mut game, &db, Seat::Second, DISCARD_EXCEPT_FAT_SPELL);
    end_turn(&mut game, &db);
    let values = next_draw_value(&game, Seat::Second, ADDED_TOKEN);
    end_turn_with(&mut game, &db, values);
    play(&mut game, &db, Seat::Second, ADDED_TOKEN);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    let restarts: usize = (0..40)
        .map(|seed| {
            generate(&db, &knowledge, &prior, seed)
                .expect("a candidate")
                .restarts
        })
        .sum();
    assert!(restarts < 100, "{restarts} restarts for 40 candidates");
}

/// 結晶として場に出たときは、手札での付与を登場時の公開情報に含めない。
#[test]
fn a_crystal_play_does_not_publish_the_hand_granted_texts() {
    let db = db();
    let hand = [HAND_GRANT_SPELL, CRYSTAL_FOLLOWER];
    let mut game = world(
        &db,
        &[1, 2, 3],
        &[1; 6],
        &hand,
        &[BLANK_SPELL, BLANK_SPELL, BLANK_SPELL],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, HAND_GRANT_SPELL);
    let index = hand_index(&game, Seat::Second, CRYSTAL_FOLLOWER);
    choose_hand(&mut game, &db, index);
    // 残りPPを結晶のコスト1にして、本体ではなく結晶の形で出す。
    game.players[Seat::Second.index()].pp = 1;
    play(&mut game, &db, Seat::Second, CRYSTAL_FOLLOWER);
    let board = &game.player(Seat::Second).board;
    assert_eq!(board.len(), 1);
    assert_eq!(board[0].card, CardId::new(CRYSTAL_AMULET));
    assert!(board[0].granted.is_empty());
    assert_eq!(board[0].hand_granted, 0);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let played = knowledge
        .events()
        .iter()
        .find_map(|event| match event {
            KnowledgeEvent::Leave {
                seat: Seat::Second,
                to: LeaveTo::Played,
                played: Some(play),
                ..
            } if play.entry.is_some() => Some(play),
            _ => None,
        })
        .expect("the crystal play");
    assert_eq!(played.played_as, Some(CardId::new(CRYSTAL_AMULET)));
    assert!(
        played
            .entry
            .as_ref()
            .expect("an amulet entry")
            .granted
            .is_empty()
    );
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let report = check(&db, &knowledge, &truth);
    assert!(report.passed(), "{report:?}");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 0..40u64 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("a candidate");
        let board = &candidate.game.player(Seat::Second).board;
        assert_eq!(board.len(), 1);
        assert_eq!(board[0].card, CardId::new(CRYSTAL_AMULET));
        assert!(board[0].granted.is_empty(), "seed {seed}");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "seed {seed}: {report:?}");
    }
}

/// 付与先として選べる札が多くても、場に出たフォロワーに能力を付与した経歴になる。
#[test]
fn two_hand_grants_reach_the_follower_that_entered_the_board() {
    let db = db();
    let hand = [HAND_GRANT_SPELL, HAND_GRANT_SPELL, FAT, 1, 2, 3, 4, 5];
    let mut game = world(&db, &[1, 2, 3], &[1; 6], &hand, &[3, 3, 3], 1);
    end_turn(&mut game, &db);
    for _ in 0..2 {
        play(&mut game, &db, Seat::Second, HAND_GRANT_SPELL);
        let index = hand_index(&game, Seat::Second, FAT);
        choose_hand(&mut game, &db, index);
    }
    play(&mut game, &db, Seat::Second, FAT);
    let expected = vec![
        (CardId::new(HAND_GRANT_SPELL), 1),
        (CardId::new(HAND_GRANT_SPELL), 1),
    ];
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 0..40u64 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("a candidate");
        let board = &candidate.game.player(Seat::Second).board;
        assert_eq!(board.len(), 1);
        assert_eq!(board[0].card, CardId::new(FAT));
        assert_eq!(board[0].granted, expected, "seed {seed}");
        for card in &candidate.game.player(Seat::Second).hand {
            assert!(
                card.granted().is_empty(),
                "seed {seed}: {:?}",
                card.granted()
            );
        }
    }
}

/// フォロワーが破壊された後も、登場時に公開された付与と一致する候補を生成する。
#[test]
fn a_hand_grant_is_checked_after_the_follower_leaves_the_board() {
    let db = db();
    let hand = [HAND_GRANT_SPELL, HAND_GRANT_SPELL, FAT, HEAVY];
    let mut game = world(&db, &[DESTROY_SPELL], &[1; 6], &hand, &[3, 3, 3], 1);
    end_turn(&mut game, &db);
    for _ in 0..2 {
        play(&mut game, &db, Seat::Second, HAND_GRANT_SPELL);
        let index = hand_index(&game, Seat::Second, FAT);
        choose_hand(&mut game, &db, index);
    }
    play(&mut game, &db, Seat::Second, FAT);
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::First, DESTROY_SPELL);
    game.step(&db, Action::Choose(Pick::Enemy(0)))
        .expect("choose the follower to destroy");
    assert!(game.player(Seat::Second).board.is_empty());
    let expected = vec![
        (CardId::new(HAND_GRANT_SPELL), 1),
        (CardId::new(HAND_GRANT_SPELL), 1),
    ];
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 0..40u64 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("a candidate");
        assert!(candidate.game.player(Seat::Second).board.is_empty());
        for card in &candidate.game.player(Seat::Second).hand {
            assert!(
                card.granted().is_empty(),
                "seed {seed}: {:?}",
                card.granted()
            );
        }
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "seed {seed}: {report:?}");
        let played = candidate
            .hypothesis
            .completed
            .events()
            .find_map(|event| match event {
                Event::Leave {
                    to: LeaveTo::Played,
                    played: Some(play),
                    ..
                } if play.entry.as_ref().is_some_and(|e| !e.granted.is_empty()) => {
                    play.entry.as_ref()
                }
                _ => None,
            })
            .expect("the follower's play entry");
        assert_eq!(played.granted, expected, "seed {seed}");
    }
}

/// まとまりを作った後に別の `Gathered`（`Target::AddedThisActivation`）が積まれても、選択肢の段は自分のまとまりを名指す。
/// 真の仮説と候補が検査を通る [rule:referent.same-sentence] [rule:visible.random-option-hidden]。
#[test]
fn a_hidden_option_after_an_activation_gather_reads_its_own_group() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[ACTIVATION_OPTION_SPELL, 1, 2],
        &[3, 3, 3],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, ACTIVATION_OPTION_SPELL);
    // 2つの能力が1枚ずつトークンを加える。
    let tokens = game
        .player(Seat::Second)
        .hand
        .iter()
        .filter(|h| h.card() == CardId::new(ADDED_TOKEN))
        .count();
    assert_eq!(tokens, 2, "the two tokens");
    let truth = truth_passes(&db, &game);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for gseed in 0..8u64 {
        let candidate = generate(&db, &knowledge, &prior, gseed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "gseed {gseed}: {report:?}");
    }
}

/// 当て先の個体が選択肢の前にデッキへ戻っても、真の仮説と候補が通り、その個体が変わる。
/// core の `mutate_reserve` はデッキの個体にも変化を当てる [rule:referent.same-sentence] [rule:visible.random-option-hidden]。
#[test]
fn a_hidden_option_whose_added_card_returned_to_deck_changes_it() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[RETURN_OPTION_SPELL, 1, 2],
        &[3, 3, 3],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, RETURN_OPTION_SPELL);
    let token = game
        .player(Seat::Second)
        .deck
        .iter()
        .find(|h| h.card() == CardId::new(ADDED_TOKEN))
        .expect("the token returned to the deck")
        .clone();
    assert!(
        matches!(token.atk_mod_total(), 1 | 2),
        "{:?}",
        token.state()
    );
    let truth = truth_passes(&db, &game);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for gseed in 0..8u64 {
        let candidate = generate(&db, &knowledge, &prior, gseed).expect("candidate");
        let token = candidate
            .game
            .player(Seat::Second)
            .deck
            .iter()
            .find(|h| h.card() == CardId::new(ADDED_TOKEN))
            .expect("the token in the candidate's deck");
        assert!(matches!(token.atk_mod_total(), 1 | 2), "gseed {gseed}");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "gseed {gseed}: {report:?}");
    }
}

/// 後で公開される同種カードの枚数が変身した枚数を上回っても、すべての個体を復元できる。
#[test]
fn a_kind_transform_with_more_visible_cards_than_it_changed_generates_a_valid_candidate() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[KIND_TRANSFORM_SPELL, 2],
        &[3, 3, 3, 3],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, KIND_TRANSFORM_SPELL);
    play(&mut game, &db, Seat::Second, 3);
    play(&mut game, &db, Seat::Second, 3);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let report = check(&db, &knowledge, &truth);
    assert!(report.passed(), "truth: {report:?}");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 1..=2 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(
            report.passed(),
            "seed {seed}: {report:?} approx {:?}",
            candidate.approximations
        );
    }
}

/// 変身後に公開されたカードは、初期デッキにない種類でも復元できる。
#[test]
fn a_kind_transform_can_create_visible_cards_missing_from_the_deck_list() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[KIND_TRANSFORM_SPELL, 2, 2],
        &[2, 1, 1, 1],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, KIND_TRANSFORM_SPELL);
    play(&mut game, &db, Seat::Second, 3);
    play(&mut game, &db, Seat::Second, 3);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let report = check(&db, &knowledge, &truth);
    assert!(report.passed(), "truth: {report:?}");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 1..=2 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(
            report.passed(),
            "seed {seed}: {report:?} approx {:?}",
            candidate.approximations
        );
    }
}

/// 観測者が相手の手札からコピーしたカードを、後で相手がプレイする。
/// 相手のデッキにその種類は1枚しかないので、コピー元と後で公開されるカードは同じ個体。
#[test]
fn a_copy_of_a_hand_card_is_the_card_played_later() {
    let db = db();
    let mut game = world(
        &db,
        &[COPY_HAND_SPELL],
        &[BLANK_SPELL, BLANK_SPELL],
        &[],
        &[2, 3, 3],
        1,
    );
    let values = next_draw_value(&game, Seat::Second, 2);
    end_turn_with(&mut game, &db, values);
    let values = next_draw_value(&game, Seat::First, BLANK_SPELL);
    end_turn_with(&mut game, &db, values);
    let values = vec![cardsim_core::RandomValue::HandCard {
        seat: Seat::Second,
        position: 0,
        card: CardId::new(2),
    }];
    play_with(&mut game, &db, Seat::First, COPY_HAND_SPELL, values);
    let values = next_draw_value(&game, Seat::Second, 3);
    end_turn_with(&mut game, &db, values);
    play(&mut game, &db, Seat::Second, 2);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 0..20u64 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(
            report.passed(),
            "seed {seed}: {report:?} approx {:?}",
            candidate.approximations
        );
    }
}

/// 相手の初期の手札にしか無いカードをコピーし、後で相手がそのカードをプレイする。
/// デッキ内の個体に結び付けた推測をそのまま使えなくても、候補を作れる。
#[test]
fn a_copied_only_hand_card_played_later_still_gives_a_candidate() {
    let db = db();
    let mut game = world(
        &db,
        &[COPY_HAND_SPELL],
        &[1; 5],
        &[BLANK_SPELL],
        &[1, 1, 1, 1, 1],
        1,
    );
    let values = vec![cardsim_core::RandomValue::HandCard {
        seat: Seat::Second,
        position: 0,
        card: CardId::new(BLANK_SPELL),
    }];
    play_with(&mut game, &db, Seat::First, COPY_HAND_SPELL, values);
    let values = next_draw_value(&game, Seat::Second, 1);
    end_turn_with(&mut game, &db, values);
    play(&mut game, &db, Seat::Second, BLANK_SPELL);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 0..20u64 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(
            report.passed(),
            "seed {seed}: {report:?} approx {:?}",
            candidate.approximations
        );
    }
}

/// 変身先と同じ種類のカードが変身前からあり、後でプレイされても、指定外の種類は変身させない。
#[test]
fn a_kind_transform_does_not_change_a_card_of_another_kind() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[KIND_TRANSFORM_SPELL, 3],
        &[1, 1, 1, 1],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, KIND_TRANSFORM_SPELL);
    play(&mut game, &db, Seat::Second, 3);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let report = check(&db, &knowledge, &truth);
    assert!(report.passed(), "truth: {report:?}");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 0..20u64 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(
            report.passed(),
            "seed {seed}: {report:?} approx {:?}",
            candidate.approximations
        );
        let mut replay = cardsim_belief::Replay::new(&db, &[]);
        for event in candidate.hypothesis.completed.events() {
            if let Event::TransformKind { from, ids, .. } = event {
                for &(old, _) in &ids.truth {
                    let kind = replay
                        .reserves()
                        .iter()
                        .find_map(|r| r.get(old))
                        .map(|(_, card)| card.card());
                    assert_eq!(
                        kind,
                        Some(*from),
                        "seed {seed}: the kind transform changed another kind"
                    );
                }
            }
            replay.apply(event).expect("the candidate replays");
        }
    }
}

/// 手札から場に出たカードと、後でプレイした同じ種類のカードは別の個体として扱う。
#[test]
fn a_soft_card_that_left_the_hand_is_not_merged_with_a_later_card() {
    let db = db();
    let mut game = world(&db, &[], &[1; 6], &[PUT_HAND_SPELL, 2, 2], &[3, 3, 3], 1);
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, PUT_HAND_SPELL);
    choose_hand(&mut game, &db, 0);
    play(&mut game, &db, Seat::Second, 2);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let report = check(&db, &knowledge, &truth);
    assert!(report.passed(), "truth: {report:?}");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 0..20u64 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(
            report.passed(),
            "seed {seed}: {report:?} approx {:?}",
            candidate.approximations
        );
    }
}

/// 相手が観測者のデッキからコピーしたカードを、一括変身で別の種類に変える。
/// コピーで加わったカードも変身の枠の容量に数える。
#[test]
fn a_copy_before_a_kind_transform_gives_the_transform_its_capacity() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[2, 1, 1, 1, 1],
        &[KIND_TRANSFORM_SPELL, COPY_DECK_SPELL, 1],
        &[1, 1, 1, 1],
        1,
    );
    end_turn(&mut game, &db);
    let values = vec![cardsim_core::RandomValue::DeckCard {
        seat: Seat::First,
        card: CardId::new(2),
        state: None,
    }];
    play_with(&mut game, &db, Seat::Second, COPY_DECK_SPELL, values);
    play(&mut game, &db, Seat::Second, KIND_TRANSFORM_SPELL);
    play(&mut game, &db, Seat::Second, 3);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let report = check(&db, &knowledge, &truth);
    assert!(report.passed(), "truth: {report:?}");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 0..20u64 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(
            report.passed(),
            "seed {seed}: {report:?} approx {:?}",
            candidate.approximations
        );
    }
}

/// 非公開の変身の後で加わった別の種類のコピーをプレイする。
/// コピーの個体を先の変身の結果に割り当ててはならない。
#[test]
fn a_kind_transform_does_not_take_the_later_copied_card() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 5],
        &[KIND_TRANSFORM_SPELL, COPY_DECK_SPELL],
        &[2, 1, 1, 1],
        1,
    );
    let values = next_draw_value(&game, Seat::Second, 2);
    end_turn_with(&mut game, &db, values);
    play(&mut game, &db, Seat::Second, KIND_TRANSFORM_SPELL);
    let values = vec![cardsim_core::RandomValue::DeckCard {
        seat: Seat::First,
        card: CardId::new(1),
        state: None,
    }];
    play_with(&mut game, &db, Seat::Second, COPY_DECK_SPELL, values);
    play(&mut game, &db, Seat::Second, 1);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let report = check(&db, &knowledge, &truth);
    assert!(report.passed(), "truth: {report:?}");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 0..20u64 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(
            report.passed(),
            "seed {seed}: {report:?} approx {:?}",
            candidate.approximations
        );
    }
}
