//! 仮説の検査器。

use cardsim_belief::{CheckKind, Hypothesis, PlayerKnowledge, UncheckedKind, check};
use cardsim_core::{CardId, EnterSource, Event, Game, Latent, Seat};

mod common;
use common::{
    BOOST_SPELL, DISCOUNT_FOLLOWER, DRAW_FOLLOWER_SPELL, ENHANCED, FAT, PICK_SPELL,
    ZONE_TRANSFORM_SPELL, choose_hand, db, end_turn, hand_index, play, world,
};

/// 記録の出来事を書き換えた仮説。
fn edited(hypothesis: &Hypothesis, mut f: impl FnMut(&mut Event)) -> Hypothesis {
    let mut completed = cardsim_core::Trace::new();
    for event in hypothesis.completed.events() {
        let mut event = event.clone();
        f(&mut event);
        completed.push(event);
    }
    Hypothesis {
        opponent_deck: hypothesis.opponent_deck.clone(),
        completed,
    }
}

/// 初期リストの個体 `id` のカードの種類を `kind` にする。
fn recast(hypothesis: &Hypothesis, id: cardsim_core::InstanceId, kind: u32) -> Hypothesis {
    edited(hypothesis, |event| {
        if let Event::Enter {
            source: EnterSource::Initial { card },
            cards,
            ..
        } = event
            && cards.truth == [id]
        {
            *card = Latent::new(CardId::new(kind), card.known_to);
        }
    })
}

fn kinds(report: &cardsim_belief::CheckReport) -> Vec<CheckKind> {
    let mut kinds: Vec<CheckKind> = report.failures.iter().map(|f| f.kind).collect();
    kinds.sort();
    kinds.dedup();
    kinds
}

/// 先攻の観測者の知識と、真の仮説。
fn setup(game: &Game) -> (PlayerKnowledge, Hypothesis) {
    let knowledge = PlayerKnowledge::observe(game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(game, Seat::First).expect("sealed");
    (knowledge, truth)
}

/// 後攻の手札の、番号 `card` の個体のID。
fn second_hand_id(game: &Game, card: u32) -> cardsim_core::InstanceId {
    let i = hand_index(game, Seat::Second, card);
    game.player(Seat::Second).hand[i].id
}

#[test]
fn the_true_hypothesis_passes() {
    let db = db();
    let mut game = world(&db, &[], &[1; 6], &[PICK_SPELL, 1, 2], &[3, 3, 3], 1);
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, PICK_SPELL);
    choose_hand(&mut game, &db, 0);
    play(&mut game, &db, Seat::Second, 1);
    let (knowledge, truth) = setup(&game);
    let report = check(&db, &knowledge, &truth);
    assert!(report.passed(), "{report:?}");
    // 選んだ手札は検査できない。
    assert!(
        report
            .unchecked
            .iter()
            .any(|u| u.kind == UncheckedKind::HiddenPick),
        "{report:?}"
    );
}

#[test]
fn a_wrong_deck_list_fails() {
    let db = db();
    let game = world(&db, &[], &[1; 6], &[1, 2], &[3, 4, 5], 1);
    let (knowledge, truth) = setup(&game);
    let mut wrong = truth.clone();
    wrong.opponent_deck[0] = CardId::new(6);
    assert_eq!(
        kinds(&check(&db, &knowledge, &wrong)),
        [CheckKind::DeckList]
    );
    assert!(check(&db, &knowledge, &truth).passed());
}

#[test]
fn a_published_kind_that_differs_from_the_individual_fails() {
    let db = db();
    let mut game = world(&db, &[], &[1; 6], &[1, 2], &[3, 3, 3], 1);
    end_turn(&mut game, &db);
    let id = second_hand_id(&game, 1);
    play(&mut game, &db, Seat::Second, 1);
    let (knowledge, truth) = setup(&game);
    let wrong = recast(&truth, id, 2);
    assert!(kinds(&check(&db, &knowledge, &wrong)).contains(&CheckKind::PublishedKind));
}

#[test]
fn a_payment_that_the_operations_do_not_explain_fails() {
    let db = db();
    let mut game = world(&db, &[], &[1; 6], &[PICK_SPELL, 1, 2], &[3, 3, 3], 1);
    let other = second_hand_id(&game, 2);
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, PICK_SPELL);
    choose_hand(&mut game, &db, 0);
    play(&mut game, &db, Seat::Second, 1);
    let (knowledge, truth) = setup(&game);
    // 仮説は、コストを下げた個体が別の個体だったことにする。プレイした個体のコストは下がっていない。
    let wrong = edited(&truth, |event| {
        if let Event::Pick { picked, .. } = event {
            *picked = Latent::new(vec![other], picked.known_to);
        }
    });
    assert_eq!(kinds(&check(&db, &knowledge, &wrong)), [CheckKind::Payment]);
}

#[test]
fn a_play_form_that_the_kind_does_not_allow_fails() {
    let db = db();
    let mut game = world(&db, &[], &[1; 6], &[ENHANCED, 1], &[3, 3, 3], 1);
    end_turn(&mut game, &db);
    let id = second_hand_id(&game, ENHANCED);
    play(&mut game, &db, Seat::Second, ENHANCED);
    let (knowledge, truth) = setup(&game);
    assert!(check(&db, &knowledge, &truth).passed());
    // 【エンハンス】を持たないフォロワーだったことにする。
    let wrong = recast(&truth, id, 1);
    assert!(kinds(&check(&db, &knowledge, &wrong)).contains(&CheckKind::PlayForm));
}

#[test]
fn entry_values_that_the_individual_does_not_explain_fail() {
    let db = db();
    let mut game = world(&db, &[], &[1; 6], &[FAT, 1], &[3, 3, 3], 1);
    end_turn(&mut game, &db);
    let id = second_hand_id(&game, FAT);
    play(&mut game, &db, Seat::Second, FAT);
    let (knowledge, truth) = setup(&game);
    assert!(check(&db, &knowledge, &truth).passed());
    let wrong = recast(&truth, id, 1);
    assert!(kinds(&check(&db, &knowledge, &wrong)).contains(&CheckKind::EntryValues));
}

#[test]
fn a_filtered_draw_that_does_not_match_the_filter_fails() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[DRAW_FOLLOWER_SPELL],
        &[
            common::BLANK_SPELL,
            1,
            common::BLANK_SPELL,
            common::BLANK_SPELL,
        ],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, DRAW_FOLLOWER_SPELL);
    let drawn = game
        .player(Seat::Second)
        .hand
        .iter()
        .find(|h| h.card == CardId::new(1))
        .expect("the follower was drawn")
        .id;
    let (knowledge, truth) = setup(&game);
    assert!(check(&db, &knowledge, &truth).passed());
    let wrong = recast(&truth, drawn, common::BLANK_SPELL);
    assert!(kinds(&check(&db, &knowledge, &wrong)).contains(&CheckKind::FilteredDraw));
}

#[test]
fn a_hypothesis_that_the_observer_could_tell_apart_fails() {
    let db = db();
    let mut game = world(&db, &[], &[1; 6], &[1, 2], &[3, 3, 3], 1);
    let (_, truth) = setup(&game);
    end_turn(&mut game, &db);
    let (knowledge, _) = setup(&game);
    // 古い時点の記録は、今の知識と出来事の数が違う。
    assert_eq!(
        kinds(&check(&db, &knowledge, &truth)),
        [CheckKind::Projection]
    );
}
#[test]
fn a_miss_while_the_hypothesis_deck_holds_a_match_fails() {
    let db = db();
    // 後攻のデッキに適合するフォロワーは無く、絞って引く効果は引けない。
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[DRAW_FOLLOWER_SPELL],
        &[common::BLANK_SPELL; 4],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, DRAW_FOLLOWER_SPELL);
    let left = game.player(Seat::Second).deck.cards()[0].id;
    let (knowledge, truth) = setup(&game);
    assert!(
        knowledge
            .events()
            .iter()
            .any(|e| matches!(e, cardsim_belief::KnowledgeEvent::DrawMissed { .. })),
        "the miss is public"
    );
    assert!(check(&db, &knowledge, &truth).passed());
    // デッキに残っている個体が、適合するフォロワーだったことにする。
    let wrong = recast(&truth, left, 1);
    // デッキのリストとの食い違い（DeckList）も同時に落ちる。
    assert!(kinds(&check(&db, &knowledge, &wrong)).contains(&CheckKind::FilteredMiss));
}

// 仮説は、自分の手札で働くはずの能力の結果を省けない。
#[test]
fn a_hypothesis_that_omits_a_hand_ability_fails_the_check() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[BOOST_SPELL, DISCOUNT_FOLLOWER],
        &[2, 3, 4],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, BOOST_SPELL);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    assert!(check(&db, &knowledge, &truth).passed());
    let mut completed = cardsim_core::Trace::new();
    for event in truth.completed.events() {
        if !matches!(event, Event::Private { .. }) {
            completed.push(event.clone());
        }
    }
    let omitted = Hypothesis {
        opponent_deck: truth.opponent_deck.clone(),
        completed,
    };
    let report = check(&db, &knowledge, &omitted);
    assert!(
        report
            .failures
            .iter()
            .any(|f| f.kind == CheckKind::HandAbility),
        "{report:?}"
    );
}

// 手札の選択を空にした仮説は、候補があるので落ちる。
#[test]
fn a_hypothesis_that_skips_a_hand_choice_with_candidates_fails_the_check() {
    let db = db();
    let mut game = world(&db, &[], &[1; 6], &[PICK_SPELL, 1, 2], &[3, 3, 3], 1);
    end_turn(&mut game, &db);
    let hand = game
        .player(Seat::Second)
        .hand
        .iter()
        .position(|c| c.card == CardId::new(PICK_SPELL))
        .expect("the spell");
    game.step(&db, cardsim_core::Action::Play { hand })
        .expect("play");
    game.step(
        &db,
        cardsim_core::Action::Choose(cardsim_core::Pick::Hand(0)),
    )
    .expect("choose");
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    assert!(check(&db, &knowledge, &truth).passed());
    let mut completed = cardsim_core::Trace::new();
    for event in truth.completed.events() {
        let mut event = event.clone();
        if let Event::Pick { picked, count, .. } = &mut event {
            picked.truth.clear();
            *count = 0;
        }
        completed.push(event);
    }
    let skipped = Hypothesis {
        opponent_deck: truth.opponent_deck.clone(),
        completed,
    };
    let report = check(&db, &knowledge, &skipped);
    assert!(
        report
            .failures
            .iter()
            .any(|f| f.kind == CheckKind::HandChoice),
        "{report:?}"
    );
}

/// 手札の変身の個体が当て先を仮説の状態で評価した個体と違えば、検査器は `HandAbility` で落とす。
/// `Private` でない変身（手札の能力の段ではない）でも、当て先は仮説の状態で評価する。
#[test]
fn a_wrong_hand_transform_target_fails_the_check() {
    let db = db();
    let mut game = world(&db, &[], &[1; 6], &[ZONE_TRANSFORM_SPELL, 1], &[3; 4], 1);
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, ZONE_TRANSFORM_SPELL);
    let (knowledge, truth) = setup(&game);
    let events: Vec<_> = truth.completed.events().collect();
    let transforms = events
        .iter()
        .filter(|event| matches!(event, Event::Transform { .. }))
        .count();
    assert_eq!(transforms, 1, "the public hand transform is in the trace");
    let wrong = edited(&truth, |event| {
        if let Event::Transform { from, .. } = event {
            from.truth.clear();
        }
    });
    let report = check(&db, &knowledge, &wrong);
    assert!(
        report
            .failures
            .iter()
            .any(|f| f.kind == CheckKind::HandAbility),
        "{report:?}"
    );
}

/// 公開の枚数と記録の枚数がずれれば、検査器は `HandSize` と `DeckSize` で落とす。
#[test]
fn a_public_size_that_the_record_does_not_explain_fails() {
    let db = db();
    let mut game = world(&db, &[], &[1; 6], &[FAT, 1], &[3; 4], 1);
    // 記録に残らない移動で、公開の手札とデッキの枚数だけをずらす。
    let second = &mut game.players[Seat::Second.index()];
    let moved = second.hand.pop().expect("the opponent has a hand card");
    let mut deck: Vec<_> = second.deck.cards().to_vec();
    deck.push(moved);
    second.deck = deck.into();
    let (knowledge, truth) = setup(&game);
    let report = check(&db, &knowledge, &truth);
    assert!(
        report
            .failures
            .iter()
            .any(|f| f.kind == CheckKind::HandSize),
        "{report:?}"
    );
    assert!(
        report
            .failures
            .iter()
            .any(|f| f.kind == CheckKind::DeckSize),
        "{report:?}"
    );
}
