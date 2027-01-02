//! 手札の見張りが参照する情報の公開範囲と、観測者の記録からの手札の復元。

use cardsim_belief::{
    Hypothesis, KnowledgeEvent, KnownList, PlayerKnowledge, check, generate, replay_truth,
};
use cardsim_core::effect::{Event, Target};
use cardsim_core::{
    Ability, Action, Actor, CardDb, CardDef, CardId, CardKind, Effect, EvolutionKind,
    EvolutionMethod, Game, HandOrigin, Keywords, Seat, Tribes, Trigger, Watch, Zone,
};

mod common;

const PLAIN: u32 = 1;
const WATCHER: u32 = 2;
const SELF_RETURNING: u32 = 3;
const COST_WATCHER: u32 = 4;
const COST_THREE_TARGET: u32 = 5;
const COST_TWO_TARGET: u32 = 6;
const TRIBE_WATCHER: u32 = 7;
const TRIBE_TARGET: u32 = 8;
const DRAWN_WATCHER: u32 = 9;
const KEYWORD_CARD: u32 = 10;
const GIVE_TO_OPPONENT: u32 = 11;

fn db() -> CardDb {
    let mut db = CardDb::new();
    for card in [
        CardDef {
            id: CardId::new(PLAIN),
            name: "belief hand facts plain".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            ..Default::default()
        },
        CardDef {
            id: CardId::new(WATCHER),
            name: "belief hand facts watcher".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities: vec![Ability::new(
                Watch::on(Event::Played)
                    .by(Actor::Ally)
                    .at(Zone::HAND)
                    .kind(CardKind::Follower),
                Effect::Buff(Target::This, 1, 1),
            )],
            ..Default::default()
        },
        CardDef {
            id: CardId::new(SELF_RETURNING),
            name: "belief hand facts returning".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities: vec![Ability::new(
                Watch::on(Event::Entered),
                Effect::ReturnToHand(Target::This),
            )],
            ..Default::default()
        },
        CardDef {
            id: CardId::new(COST_WATCHER),
            name: "belief hand facts cost watcher".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities: vec![Ability::new(
                Watch::on(Event::Evolved {
                    kind: EvolutionKind::Either,
                    method: EvolutionMethod::Either,
                })
                .by(Actor::Ally)
                .at(Zone::HAND)
                .kind(CardKind::Follower)
                .original_cost(3),
                Effect::ModifyCost(Target::This, -1),
            )],
            ..Default::default()
        },
        CardDef {
            id: CardId::new(COST_THREE_TARGET),
            name: "belief hand facts cost three".to_string(),
            kind: CardKind::Follower,
            cost: 3,
            atk: 2,
            life: 2,
            ..Default::default()
        },
        CardDef {
            id: CardId::new(COST_TWO_TARGET),
            name: "belief hand facts cost two".to_string(),
            kind: CardKind::Follower,
            cost: 2,
            atk: 2,
            life: 2,
            ..Default::default()
        },
        CardDef {
            id: CardId::new(TRIBE_WATCHER),
            name: "belief hand facts tribe watcher".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities: vec![Ability::new(
                Watch::on(Event::Evolved {
                    kind: EvolutionKind::Either,
                    method: EvolutionMethod::Either,
                })
                .by(Actor::Ally)
                .at(Zone::HAND)
                .kind(CardKind::Follower)
                .tribe(Tribes::from_id(1)),
                Effect::Buff(Target::This, 1, 1),
            )],
            ..Default::default()
        },
        CardDef {
            id: CardId::new(TRIBE_TARGET),
            name: "belief hand facts tribe target".to_string(),
            kind: CardKind::Follower,
            cost: 3,
            atk: 2,
            life: 2,
            ..Default::default()
        },
        CardDef {
            id: CardId::new(common::DRAW_SPELL),
            name: "belief hand facts draw spell".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![Ability::new(Trigger::Spell, Effect::Draw(1.into()))],
            ..Default::default()
        },
        CardDef {
            id: CardId::new(DRAWN_WATCHER),
            name: "belief hand facts drawn watcher".to_string(),
            kind: CardKind::Follower,
            cost: 2,
            atk: 1,
            life: 1,
            abilities: vec![Ability::new(
                Watch::on(Event::Drawn).at(Zone::HAND).cost_in(1 << 2),
                Effect::ModifyCost(Target::This, -1),
            )],
            ..Default::default()
        },
        CardDef {
            id: CardId::new(KEYWORD_CARD),
            name: "belief hand facts keyword card".to_string(),
            kind: CardKind::Follower,
            cost: 2,
            atk: 2,
            life: 2,
            keywords: Keywords::WARD,
            ..Default::default()
        },
        CardDef {
            id: CardId::new(GIVE_TO_OPPONENT),
            name: "belief hand facts give to opponent".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![Ability::new(
                Trigger::Spell,
                Effect::AddToOpponentHand(CardId::new(KEYWORD_CARD), 1.into()),
            )],
            ..Default::default()
        },
    ] {
        db.insert(card);
    }
    db
}

fn assert_hands_and_observers_match(db: &CardDb, game: &Game) {
    let reserves = replay_truth(db, game.trace().expect("sealed")).expect("replays");
    for seat in [Seat::First, Seat::Second] {
        assert_eq!(
            reserves[seat.index()].hand,
            game.player(seat).hand,
            "{seat:?}: the replayed hand matches"
        );
        let knowledge = PlayerKnowledge::observe(game, seat).expect("knowledge");
        let truth = Hypothesis::from_truth(game, seat).expect("sealed");
        let report = check(db, &knowledge, &truth);
        assert!(report.passed(), "{seat:?}: {report:?}");
    }
}

/// プレイしたフォロワーが先に場を離れても手札の見張りは働く。両方の観測者の記録から復元した手札は実際の手札と一致する。
#[test]
fn a_hand_play_fact_replays_from_both_observers() {
    let db = db();
    let mut game = common::world(
        &db,
        &[SELF_RETURNING, WATCHER],
        &[PLAIN; 10],
        &[PLAIN],
        &[PLAIN; 10],
        1,
    );
    common::play(&mut game, &db, Seat::First, SELF_RETURNING);
    let watcher = game
        .player(Seat::First)
        .hand
        .iter()
        .find(|card| card.card() == CardId::new(WATCHER))
        .expect("the watcher stays in hand");
    assert_eq!(
        (watcher.state().atk_mod, watcher.state().life_mod),
        (1, 1),
        "the hand watch matches the played follower's kind"
    );
    for seat in [Seat::First, Seat::Second] {
        let knowledge = PlayerKnowledge::observe(&game, seat).expect("knowledge");
        let mut queued = Vec::new();
        let mut resolved = Vec::new();
        for event in knowledge.events() {
            match event {
                KnowledgeEvent::HandGroupQueued {
                    origin: HandOrigin::CardPlayed { played },
                    ..
                } => queued.push(*played),
                KnowledgeEvent::HandGroupResolved {
                    origin: HandOrigin::CardPlayed { played },
                    ..
                } => resolved.push(*played),
                _ => {}
            }
        }
        for (name, groups) in [("queued", queued), ("resolved", resolved)] {
            assert_eq!(groups.len(), 1, "{seat:?} {name}");
            assert_eq!(groups[0].card, CardId::new(SELF_RETURNING));
            assert!(!groups[0].enhanced);
            assert!(!groups[0].loot);
            if seat == Seat::First {
                assert_eq!(groups[0].cost_changed_follower, Some(false));
            } else {
                assert_eq!(groups[0].cost_changed_follower, None);
            }
        }
    }
    assert_hands_and_observers_match(&db, &game);
}

/// プレイする直前の手札のコストが変わっていたかは、相手の記録に伏せる。
#[test]
fn a_play_fact_hides_a_changed_cost_from_the_opponent() {
    let db = db();
    let mut game = common::world(&db, &[PLAIN], &[PLAIN; 10], &[PLAIN], &[PLAIN; 10], 1);
    game.players[Seat::First.index()].hand[0].state_mut().cost = cardsim_core::Timed::settled(-1);
    common::play(&mut game, &db, Seat::First, PLAIN);
    for seat in [Seat::First, Seat::Second] {
        let knowledge = PlayerKnowledge::observe(&game, seat).expect("knowledge");
        let mut seen = Vec::new();
        for event in knowledge.events() {
            match event {
                KnowledgeEvent::HandGroupQueued {
                    controller: Seat::First,
                    origin: HandOrigin::CardPlayed { played },
                    ..
                }
                | KnowledgeEvent::HandGroupResolved {
                    controller: Seat::First,
                    origin: HandOrigin::CardPlayed { played },
                    ..
                } => seen.push(played.cost_changed_follower),
                _ => {}
            }
        }
        assert!(!seen.is_empty(), "{seat:?} sees the play group");
        let expected = if seat == Seat::First {
            Some(true)
        } else {
            None
        };
        assert!(seen.iter().all(|&v| v == expected), "{seat:?}: {seen:?}");
    }
}

/// 手札の見張りは進化したカードの元のコストで照合する。両方の観測者の記録から復元した手札は実際の手札と一致する。
#[test]
fn a_hand_evolution_fact_replays_from_both_observers() {
    let db = db();
    for (target, expected_cost_mod) in [(COST_THREE_TARGET, -1), (COST_TWO_TARGET, 0)] {
        let mut game = common::world(
            &db,
            &[COST_WATCHER, target],
            &[PLAIN; 10],
            &[PLAIN],
            &[PLAIN; 10],
            1,
        );
        {
            let me = &mut game.players[Seat::First.index()];
            me.turns_taken = 8;
            me.ep = 1;
            me.max_pp = 10;
            me.pp = 10;
        }
        game.step(&db, Action::Play { hand: 1 }).unwrap();
        game.step(&db, Action::Evolve { unit: 0 }).unwrap();
        let watcher = game
            .player(Seat::First)
            .hand
            .iter()
            .find(|card| card.card() == CardId::new(COST_WATCHER))
            .expect("the watcher stays in hand");
        assert_eq!(
            watcher.state().cost.permanent(),
            expected_cost_mod,
            "target cost {target}"
        );
        for seat in [Seat::First, Seat::Second] {
            let knowledge = PlayerKnowledge::observe(&game, seat).expect("knowledge");
            let mut queued = Vec::new();
            let mut resolved = Vec::new();
            for event in knowledge.events() {
                match event {
                    KnowledgeEvent::HandGroupQueued {
                        controller: Seat::First,
                        origin: HandOrigin::AllyEvolved { card, .. },
                        ..
                    } => queued.push(*card),
                    KnowledgeEvent::HandGroupResolved {
                        controller: Seat::First,
                        origin: HandOrigin::AllyEvolved { card, .. },
                        ..
                    } => resolved.push(*card),
                    _ => {}
                }
            }
            let target = CardId::new(target);
            assert!(queued.contains(&target), "{seat:?} queued {queued:?}");
            assert!(resolved.contains(&target), "{seat:?} resolved {resolved:?}");
        }
        assert_hands_and_observers_match(&db, &game);
    }
}

/// 手札の見張りは引いた時点のコストで照合する。
/// 相手の記録には引いたカードのIDとコストを出さない。
#[test]
fn a_drawn_hand_fact_hides_the_card_and_cost_from_the_opponent() {
    let db = db();
    let mut game = common::world(
        &db,
        &[common::DRAW_SPELL],
        &[DRAWN_WATCHER, PLAIN, PLAIN],
        &[PLAIN],
        &[PLAIN; 10],
        1,
    );
    let values = common::next_draw_value(&game, Seat::First, DRAWN_WATCHER);
    common::play_with(&mut game, &db, Seat::First, common::DRAW_SPELL, values);
    let watcher = game
        .player(Seat::First)
        .hand
        .iter()
        .find(|card| card.card() == CardId::new(DRAWN_WATCHER))
        .expect("the drawn watcher is in hand");
    assert_eq!(
        watcher.state().cost.permanent(),
        -1,
        "the drawn watch uses cost 2"
    );
    for seat in [Seat::First, Seat::Second] {
        let knowledge = PlayerKnowledge::observe(&game, seat).expect("knowledge");
        let drawn: Vec<HandOrigin> = knowledge
            .events()
            .iter()
            .filter_map(|event| match event {
                KnowledgeEvent::HandGroupQueued {
                    origin: HandOrigin::Drawn { .. },
                    ..
                }
                | KnowledgeEvent::HandGroupResolved {
                    origin: HandOrigin::Drawn { .. },
                    ..
                } => Some(match event {
                    KnowledgeEvent::HandGroupQueued { origin, .. }
                    | KnowledgeEvent::HandGroupResolved { origin, .. } => origin.clone(),
                    _ => unreachable!(),
                }),
                _ => None,
            })
            .collect();
        assert!(!drawn.is_empty(), "{seat:?} sees the drawn group");
        for origin in drawn {
            match origin {
                HandOrigin::Drawn {
                    card,
                    cost,
                    keywords,
                } if seat == Seat::First => {
                    assert_eq!(card, Some(CardId::new(DRAWN_WATCHER)));
                    assert_eq!(cost, Some(2));
                    assert_eq!(keywords, Keywords::NONE);
                }
                HandOrigin::Drawn {
                    card,
                    cost,
                    keywords,
                } => {
                    assert_eq!(card, None, "the opponent does not see the drawn card");
                    assert_eq!(cost, None, "the opponent does not see the drawn cost");
                    assert_eq!(keywords, Keywords::NONE);
                }
                _ => unreachable!(),
            }
        }
    }
    assert_hands_and_observers_match(&db, &game);
}

/// 引いたカードのキーワードは、相手の記録に伏せる。
#[test]
fn a_drawn_hand_fact_hides_the_keyword_from_the_opponent() {
    let db = db();
    let mut game = common::world(
        &db,
        &[common::DRAW_SPELL],
        &[KEYWORD_CARD, PLAIN, PLAIN],
        &[PLAIN],
        &[PLAIN; 10],
        1,
    );
    let values = common::next_draw_value(&game, Seat::First, KEYWORD_CARD);
    common::play_with(&mut game, &db, Seat::First, common::DRAW_SPELL, values);
    for seat in [Seat::First, Seat::Second] {
        let knowledge = PlayerKnowledge::observe(&game, seat).expect("knowledge");
        let mut seen = Vec::new();
        for event in knowledge.events() {
            match event {
                KnowledgeEvent::HandGroupQueued {
                    controller: Seat::First,
                    origin: HandOrigin::Drawn { keywords, .. },
                    ..
                }
                | KnowledgeEvent::HandGroupResolved {
                    controller: Seat::First,
                    origin: HandOrigin::Drawn { keywords, .. },
                    ..
                } => seen.push(*keywords),
                _ => {}
            }
        }
        assert!(!seen.is_empty(), "{seat:?} sees the drawn group");
        let expected = if seat == Seat::First {
            Keywords::WARD
        } else {
            Keywords::NONE
        };
        assert!(seen.iter().all(|&v| v == expected), "{seat:?}: {seen:?}");
    }
}

/// 相手の観測だけから作った候補は、引いたカードのコストを埋めて手札の見張りを働かせる。
#[test]
fn a_candidate_fills_the_drawn_cost_for_the_opponent_hand_watch() {
    let db = db();
    let mut game = common::world(
        &db,
        &[common::DRAW_SPELL],
        &[DRAWN_WATCHER, DRAWN_WATCHER, DRAWN_WATCHER],
        &[PLAIN],
        &[PLAIN; 10],
        1,
    );
    let values = common::next_draw_value(&game, Seat::First, DRAWN_WATCHER);
    common::play_with(&mut game, &db, Seat::First, common::DRAW_SPELL, values);
    let drawn = game
        .player(Seat::First)
        .hand
        .iter()
        .find(|card| card.card() == CardId::new(DRAWN_WATCHER))
        .expect("the drawn watcher is in hand");
    assert_eq!(
        drawn.state().cost.permanent(),
        -1,
        "core fires the drawn watch"
    );
    let knowledge = PlayerKnowledge::observe(&game, Seat::Second).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::Second).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    for seed in 1..=5 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "seed {seed}: {report:?}");
        let card = candidate
            .game
            .player(Seat::First)
            .hand
            .iter()
            .find(|card| card.card() == CardId::new(DRAWN_WATCHER))
            .expect("the candidate drew the watcher");
        assert_eq!(
            card.state().cost.permanent(),
            -1,
            "seed {seed}: the candidate fills the drawn cost"
        );
    }
}

/// 相手の観測だけから作った候補は、プレイしたカードのコスト変更の有無を埋める。
#[test]
fn a_candidate_fills_the_played_cost_fact_for_the_opponent() {
    let db = db();
    let mut game = common::world(&db, &[PLAIN], &[PLAIN; 10], &[PLAIN], &[PLAIN; 10], 1);
    common::play(&mut game, &db, Seat::First, PLAIN);
    let knowledge = PlayerKnowledge::observe(&game, Seat::Second).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::Second).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    let candidate = generate(&db, &knowledge, &prior, 1).expect("candidate");
    let report = check(&db, &knowledge, &candidate.hypothesis);
    assert!(report.passed(), "{report:?}");
    let mut seen = Vec::new();
    for event in candidate.hypothesis.completed.events() {
        match event {
            cardsim_core::Event::HandGroupQueued {
                controller: Seat::First,
                origin: HandOrigin::CardPlayed { played },
                ..
            }
            | cardsim_core::Event::HandGroupResolved {
                controller: Seat::First,
                origin: HandOrigin::CardPlayed { played },
                ..
            } => seen.push(played.cost_changed_follower),
            _ => {}
        }
    }
    assert!(!seen.is_empty(), "the candidate has the play group");
    assert!(seen.iter().all(|&value| value == Some(false)), "{seen:?}");
}

/// 引いたときの値引きでコストが変わったフォロワーをプレイすると、相手の観測だけから作った候補にも、変わっていたことが入る。
/// 引いたときの伏せた値を候補のカードで埋めないと、値引きが働かず、プレイの事実を埋める値も変わらない。
#[test]
fn a_candidate_fills_a_changed_cost_from_the_drawn_discount() {
    let db = db();
    let mut game = common::world(
        &db,
        &[common::DRAW_SPELL],
        &[DRAWN_WATCHER, PLAIN, PLAIN],
        &[PLAIN],
        &[PLAIN; 10],
        1,
    );
    {
        let me = &mut game.players[Seat::First.index()];
        me.max_pp = 10;
        me.pp = 10;
    }
    let values = common::next_draw_value(&game, Seat::First, DRAWN_WATCHER);
    common::play_with(&mut game, &db, Seat::First, common::DRAW_SPELL, values);
    common::play(&mut game, &db, Seat::First, DRAWN_WATCHER);
    let knowledge = PlayerKnowledge::observe(&game, Seat::Second).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::Second).expect("sealed");
    let prior = KnownList::new(truth.opponent_deck.clone());
    let candidate = generate(&db, &knowledge, &prior, 1).expect("candidate");
    let report = check(&db, &knowledge, &candidate.hypothesis);
    assert!(report.passed(), "{report:?}");
    let mut seen = Vec::new();
    for event in candidate.hypothesis.completed.events() {
        if let cardsim_core::Event::HandGroupQueued {
            controller: Seat::First,
            origin: HandOrigin::CardPlayed { played },
            ..
        } = event
        {
            seen.push((played.card, played.cost_changed_follower));
        }
    }
    assert_eq!(
        seen.last().copied(),
        Some((CardId::new(DRAWN_WATCHER), Some(true))),
        "the discounted follower was played with a changed cost: {seen:?}"
    );
}
/// 手札の見張りは、進化時点でフォロワーに付与されていたタイプも照合に使う。
/// 両方の観測者の記録から復元した手札は実際の手札と一致する。
#[test]
fn a_granted_tribe_evolution_fact_replays_from_both_observers() {
    let db = db();
    let mut game = common::world(
        &db,
        &[TRIBE_WATCHER, TRIBE_TARGET],
        &[PLAIN; 10],
        &[PLAIN],
        &[PLAIN; 10],
        1,
    );
    {
        let me = &mut game.players[Seat::First.index()];
        me.turns_taken = 8;
        me.ep = 1;
        me.max_pp = 10;
        me.pp = 10;
    }
    common::play(&mut game, &db, Seat::First, TRIBE_TARGET);
    {
        let me = &mut game.players[Seat::First.index()];
        let unit = me.board.first_mut().expect("the target entered the board");
        unit.tribes = unit.tribes.union(Tribes::from_id(1));
    }
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    let watcher = game
        .player(Seat::First)
        .hand
        .iter()
        .find(|card| card.card() == CardId::new(TRIBE_WATCHER))
        .expect("the watcher stays in hand");
    assert_eq!(
        (watcher.state().atk_mod, watcher.state().life_mod),
        (1, 1),
        "the hand watch sees the granted tribe"
    );
    for seat in [Seat::First, Seat::Second] {
        let knowledge = PlayerKnowledge::observe(&game, seat).expect("knowledge");
        let tribes: Vec<Tribes> = knowledge
            .events()
            .iter()
            .filter_map(|event| match event {
                KnowledgeEvent::HandGroupQueued {
                    origin: HandOrigin::AllyEvolved { tribes, .. },
                    ..
                } => Some(*tribes),
                _ => None,
            })
            .collect();
        assert_eq!(
            tribes,
            vec![Tribes::from_id(1)],
            "{seat:?} sees the event tribe"
        );
    }
    assert_hands_and_observers_match(&db, &game);
}

/// 相手の手札に加えた名指しのカードは、加えた側が作る候補の相手手札にも入る [rule:zones.hand-add-opponent] [rule:visible.named-add]。
#[test]
fn a_named_card_given_to_the_opponent_is_known_to_the_giver() {
    let db = db();
    let mut game = common::world(
        &db,
        &[GIVE_TO_OPPONENT],
        &[PLAIN; 10],
        &[PLAIN; 3],
        &[PLAIN; 10],
        1,
    );
    common::play(&mut game, &db, Seat::First, GIVE_TO_OPPONENT);
    assert_hands_and_observers_match(&db, &game);

    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let prior = KnownList::new(vec![CardId::new(PLAIN); 13]);
    for seed in 0..8 {
        let candidate = generate(&db, &knowledge, &prior, seed).expect("candidate");
        let given = candidate
            .game
            .player(Seat::Second)
            .hand
            .iter()
            .filter(|card| card.card() == CardId::new(KEYWORD_CARD))
            .count();
        assert_eq!(given, 1, "seed {seed}");
    }
}
