//! 仮説の検査器。

use cardsim_belief::{CheckKind, Hypothesis, PlayerKnowledge, UncheckedKind, check};
use cardsim_core::{Action, CardId, EnterSource, Event, Game, Latent, LeaveTo, Pick, Picker, Seat};

mod common;
use common::{
    BANISH_CHEAP_DECK_SPELL, BANISH_HAND_SPELL, BOOST_SPELL, CHEAP, COPY_LEFT_TWO_SPELL, COSTLY,
    DEDUPE_SPELL, DESTROY_SPELL, DISCOUNT_FOLLOWER, DRAW_FOLLOWER_SPELL, ENHANCED, FAT,
    HAND_GRANT_SPELL, HEAVY, KIND_TRANSFORM_SPELL, PICK_SPELL, RANDOM_PICK_SPELL,
    ZONE_TRANSFORM_SPELL, choose_hand, db, end_turn, end_turn_with, hand_index, next_draw_value,
    play, world,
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

/// ユニットが破壊された後も、登場時の公開の付与と食い違う仮説を `EntryValues` で報告する。
#[test]
fn entry_grants_that_the_hand_individual_does_not_explain_fail() {
    let db = db();
    let hand = [HAND_GRANT_SPELL, HAND_GRANT_SPELL, FAT, HEAVY];
    let mut game = world(&db, &[DESTROY_SPELL], &[1; 6], &hand, &[3, 3, 3], 1);
    end_turn(&mut game, &db);
    let a = second_hand_id(&game, FAT);
    let b = second_hand_id(&game, HEAVY);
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
    let (knowledge, truth) = setup(&game);
    assert!(check(&db, &knowledge, &truth).passed());
    // 登場時の公開の値は変えず、2回目の付与先だけを手札に残った個体に差し替える。
    let mut seen = false;
    let wrong = edited(&truth, |event| {
        if let Event::Pick { picked, .. } = event
            && picked.truth == [a]
        {
            if seen {
                *picked = Latent::new(vec![b], picked.known_to);
            }
            seen = true;
        }
    });
    assert_eq!(
        kinds(&check(&db, &knowledge, &wrong)),
        [CheckKind::EntryValues]
    );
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
        .find(|h| h.card() == CardId::new(1))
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
        .position(|c| c.card() == CardId::new(PICK_SPELL))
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
            count.truth = 0;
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

/// 手札で変身した個体が仮説で当て先を評価した結果と一致しなければ `HandAbility` で落とす。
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

/// 一括変身で指定外の種類のカードを置き換える仮説は `Replay` で落とす。
#[test]
fn a_kind_transform_that_changes_another_kind_fails_the_check() {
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
    let (knowledge, truth) = setup(&game);
    assert!(check(&db, &knowledge, &truth).passed());
    let one = truth
        .completed
        .events()
        .find_map(|event| match event {
            Event::Enter {
                seat: Seat::Second,
                source: EnterSource::Initial { card },
                cards,
                ..
            } if card.truth == CardId::new(1) => cards.truth.first().copied(),
            _ => None,
        })
        .expect("a one-cost card in the initial deck");
    let wrong = edited(&truth, |event| {
        if let Event::TransformKind { ids, .. } = event {
            ids.truth.push((one, cardsim_core::InstanceId(9999)));
        }
    });
    assert_eq!(kinds(&check(&db, &knowledge, &wrong)), [CheckKind::Replay]);
}

/// 後攻がターン開始時に1枚引いて手札 `hand` の左端のスペルを使った盤面と、使用直前の手札の個体ID。
fn after_a_hand_spell(hand: &[u32]) -> (Game, Vec<cardsim_core::InstanceId>) {
    let db = db();
    let mut game = world(&db, &[], &[1; 6], hand, &[3, 3, 3], 1);
    end_turn(&mut game, &db);
    let before = game
        .player(Seat::Second)
        .hand
        .iter()
        .map(|card| card.id)
        .collect();
    play(&mut game, &db, Seat::Second, hand[0]);
    (game, before)
}

/// 手札から個体 `id`（種類 `kind`）が消滅したことにする。
fn banishing(hypothesis: &Hypothesis, id: cardsim_core::InstanceId, kind: u32) -> Hypothesis {
    edited(hypothesis, |event| match event {
        Event::Pick { picked, .. } => picked.truth = vec![id],
        Event::Leave {
            to: LeaveTo::Banished,
            cards,
            kinds,
            ..
        } => {
            cards.truth = vec![id];
            kinds.truth = vec![CardId::new(kind)];
        }
        _ => {}
    })
}

#[test]
fn banishing_a_hand_card_that_is_not_the_cheapest_fails() {
    let db = db();
    let (game, before) = after_a_hand_spell(&[BANISH_HAND_SPELL, 1, HEAVY]);
    let (knowledge, truth) = setup(&game);
    assert!(check(&db, &knowledge, &truth).passed());
    // 手札で一番コストの高い札を消滅させたことにする。
    let wrong = banishing(&truth, before[2], HEAVY);
    assert_eq!(
        kinds(&check(&db, &knowledge, &wrong)),
        [CheckKind::RandomPick]
    );
    // 選んだ札とは別の札が消滅したことにする。
    let other = edited(&truth, |event| {
        if let Event::Leave {
            to: LeaveTo::Banished,
            cards,
            kinds,
            ..
        } = event
        {
            cards.truth = vec![before[2]];
            kinds.truth = vec![CardId::new(HEAVY)];
        }
    });
    assert!(kinds(&check(&db, &knowledge, &other)).contains(&CheckKind::RandomPick));
}

#[test]
fn copying_a_card_outside_the_left_of_the_hand_fails() {
    let db = db();
    let (game, before) = after_a_hand_spell(&[COPY_LEFT_TWO_SPELL, 1, 2, 3]);
    let (knowledge, truth) = setup(&game);
    assert!(check(&db, &knowledge, &truth).passed());
    // 左から2枚目の代わりに、3枚目を写したことにする。
    let wrong = edited(&truth, |event| match event {
        Event::Pick { picked, .. } => picked.truth = vec![before[1], before[3]],
        Event::Enter {
            source: EnterSource::CopyOf { of, .. },
            ..
        } if of.truth == [before[2]] => of.truth = vec![before[3]],
        _ => {}
    });
    assert!(kinds(&check(&db, &knowledge, &wrong)).contains(&CheckKind::EffectPick));
}

/// 捨てた枚数や消滅した枚数は公開なので、0枚に変えると射影が変わる。ここでは枚数が非公開の選択を使う。
#[test]
fn picking_nothing_while_holding_a_match_fails() {
    let db = db();
    let (game, _) = after_a_hand_spell(&[RANDOM_PICK_SPELL, 1]);
    let (knowledge, truth) = setup(&game);
    assert!(check(&db, &knowledge, &truth).passed());
    let nothing = edited(&truth, |event| {
        if let Event::Pick { picked, count, .. } = event {
            picked.truth.clear();
            count.truth = 0;
        }
    });
    assert_eq!(
        kinds(&check(&db, &knowledge, &nothing)),
        [CheckKind::RandomPick]
    );
}

/// 後攻が山札 `deck` から `drawn` を引いて `spell` を使った盤面と、使用直前の山札の個体。
fn after_a_deck_banish(
    spell: u32,
    deck: &[u32],
    drawn: u32,
) -> (Game, Vec<(cardsim_core::InstanceId, CardId)>) {
    let db = db();
    let mut game = world(&db, &[], &[1; 6], &[spell], deck, 1);
    let values = next_draw_value(&game, Seat::Second, drawn);
    end_turn_with(&mut game, &db, values);
    let before = game
        .player(Seat::Second)
        .deck
        .iter()
        .map(|card| (card.id, card.card()))
        .collect();
    play(&mut game, &db, Seat::Second, spell);
    (game, before)
}

fn banished_ids(hypothesis: &Hypothesis) -> Vec<cardsim_core::InstanceId> {
    hypothesis
        .completed
        .events()
        .find_map(|event| match event {
            Event::Leave {
                to: LeaveTo::Banished,
                cards,
                ..
            } => Some(cards.truth.clone()),
            _ => None,
        })
        .expect("the deck banish")
}

/// 消滅する個体 `old` を `new`（種類 `kind`）にすり替えた仮説。`pick` と `leave` で書き換える出来事を選ぶ。
fn banish_instead(
    hypothesis: &Hypothesis,
    old: cardsim_core::InstanceId,
    (new, kind): (cardsim_core::InstanceId, CardId),
    pick: bool,
    leave: bool,
) -> Hypothesis {
    edited(hypothesis, |event| match event {
        Event::Pick {
            by: Picker::Effect(_),
            picked,
            ..
        } if pick => {
            for id in &mut picked.truth {
                if *id == old {
                    *id = new;
                }
            }
        }
        Event::Leave {
            to: LeaveTo::Banished,
            cards,
            kinds,
            ..
        } if leave => {
            for (id, card) in cards.truth.iter_mut().zip(&mut kinds.truth) {
                if *id == old {
                    (*id, *card) = (new, kind);
                }
            }
        }
        _ => {}
    })
}

/// 効果による選択も直後の消滅も未検査に数えない。
fn assert_banish_is_checked(report: &cardsim_belief::CheckReport) {
    assert!(report.passed(), "{report:?}");
    assert!(
        report.unchecked.iter().all(|u| !matches!(
            u.kind,
            UncheckedKind::HiddenPick | UncheckedKind::HiddenLeave
        )),
        "{report:?}"
    );
}

#[test]
fn a_deck_banish_that_does_not_follow_its_condition_fails_the_check() {
    let db = db();
    let (game, before) = after_a_deck_banish(
        BANISH_CHEAP_DECK_SPELL,
        &[CHEAP, CHEAP, COSTLY, COSTLY],
        COSTLY,
    );
    let (knowledge, truth) = setup(&game);
    assert_banish_is_checked(&check(&db, &knowledge, &truth));
    let banished = banished_ids(&truth);
    assert_eq!(banished.len(), 2);
    let costly = *before
        .iter()
        .find(|(id, card)| *card == CardId::new(COSTLY) && !banished.contains(id))
        .filter(|(id, _)| game.player(Seat::Second).deck.iter().any(|c| c.id == *id))
        .expect("the card that stays");
    // 選択と退出の両方または片方で、条件に合う札を合わない札にすり替える。枚数は変えない。
    for (pick, leave) in [(true, true), (false, true), (true, false)] {
        let wrong = banish_instead(&truth, banished[0], costly, pick, leave);
        let report = check(&db, &knowledge, &wrong);
        assert!(
            kinds(&report).contains(&CheckKind::EffectPick),
            "pick {pick}, leave {leave}: {report:?}"
        );
    }
}

#[test]
fn a_dedupe_that_leaves_two_copies_of_a_card_fails_the_check() {
    let db = db();
    let (game, before) = after_a_deck_banish(DEDUPE_SPELL, &[CHEAP, CHEAP, COSTLY, HEAVY], HEAVY);
    let (knowledge, truth) = setup(&game);
    assert_banish_is_checked(&check(&db, &knowledge, &truth));
    let banished = banished_ids(&truth);
    assert_eq!(banished.len(), 1);
    let costly = *before
        .iter()
        .find(|(_, card)| *card == CardId::new(COSTLY))
        .expect("the only copy");
    // 重複しない札を消滅させ、同名の2枚を残す。
    let wrong = banish_instead(&truth, banished[0], costly, true, true);
    let report = check(&db, &knowledge, &wrong);
    assert!(
        kinds(&report).contains(&CheckKind::EffectPick),
        "{report:?}"
    );
}

/// 公開では1枚消滅したのに、仮説の山札には条件に合う札が無い。選んだ個体を空にしても見逃さない。
#[test]
fn a_deck_banish_that_picks_fewer_cards_than_it_says_fails_the_check() {
    let db = db();
    let (game, _) = after_a_deck_banish(
        BANISH_CHEAP_DECK_SPELL,
        &[CHEAP, COSTLY, COSTLY, COSTLY],
        COSTLY,
    );
    let (knowledge, truth) = setup(&game);
    assert_banish_is_checked(&check(&db, &knowledge, &truth));
    let banished = banished_ids(&truth);
    assert_eq!(banished.len(), 1);
    // 引いた札と消滅した札の種類を入れ替える。初期デッキの枚数は変わらない。
    let drawn = second_hand_id(&game, COSTLY);
    let swapped = recast(&recast(&truth, drawn, CHEAP), banished[0], COSTLY);
    let wrong = edited(&swapped, |event| match event {
        Event::Pick {
            by: Picker::Effect(_),
            picked,
            ..
        } => picked.truth.clear(),
        Event::Leave {
            to: LeaveTo::Banished,
            kinds,
            ..
        } => kinds.truth = vec![CardId::new(COSTLY)],
        Event::HandGroupQueued { snapshot, .. } => {
            for (id, card) in &mut snapshot.truth {
                if *id == drawn {
                    *card = CardId::new(CHEAP);
                }
            }
        }
        _ => {}
    });
    assert_eq!(
        kinds(&check(&db, &knowledge, &wrong)),
        [CheckKind::EffectPick]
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
