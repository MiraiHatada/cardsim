//! 隠れた領域の記録：封の仕方、積む所、乱数の公開性 [arch:trace.events] [arch:trace.seal]。

use cardsim_core::effect::Target as EffectTarget;
use cardsim_core::{
    Ability, Action, CardDb, CardDef, CardFilter, CardId, CardKind, ChoiceFilter, Effect, Event,
    Game, Picker, RandomClass, Seat, SeatSet, Selector, SetupError, Trigger, Value,
};

use crate::common::{build_game, deck, player_mut};

const FOLLOWER: u32 = 1;
const DRAW_ONE: u32 = 2;
/// 自分の手札1枚を選び、コストを-1するスペル。
const PICK_AND_COST_DOWN: u32 = 3;
/// 自分の手札からランダムに1枚を覚え、コストを-1するスペル。
const RANDOM_AND_COST_DOWN: u32 = 4;

fn def(id: u32, kind: CardKind, abilities: Vec<Ability>) -> CardDef {
    CardDef {
        id: CardId::new(id),
        name: format!("trace test {id}"),
        kind,
        cost: 1,
        atk: 1,
        life: 1,
        abilities,
        ..Default::default()
    }
}

fn trace_db() -> CardDb {
    let mut db = CardDb::new();
    for card in [
        def(FOLLOWER, CardKind::Follower, Vec::new()),
        def(
            DRAW_ONE,
            CardKind::Spell,
            vec![Ability::new(Trigger::Spell, Effect::Draw(Value::Const(1)))],
        ),
        def(
            PICK_AND_COST_DOWN,
            CardKind::Spell,
            vec![
                Ability::new(
                    Trigger::Spell,
                    Effect::ModifyCost(EffectTarget::Chosen(0), -1),
                )
                .choose(ChoiceFilter::AllyHandCard, 1),
            ],
        ),
        def(
            RANDOM_AND_COST_DOWN,
            CardKind::Spell,
            vec![Ability::new(
                Trigger::Spell,
                Effect::Seq(vec![
                    Effect::Remember(EffectTarget::RandomAllyHandCardsMatching(
                        CardFilter::ANY,
                        1,
                    )),
                    Effect::ModifyCost(EffectTarget::Remembered, -1),
                ]),
            )],
        ),
    ] {
        db.insert(card);
    }
    db
}

/// 手札を `hand` にして `Phase::Main(Seat::First)` の、封をしたゲーム。
fn game(db: &CardDb, hand: &[u32]) -> Game {
    let decks = [deck(FOLLOWER, 30), deck(FOLLOWER, 30)];
    let mut g = build_game(db, decks, 7);
    let me = player_mut(&mut g, Seat::First);
    me.max_pp = 10;
    me.pp = 10;
    me.hand = hand
        .iter()
        .enumerate()
        .map(|(i, &card)| crate::common::make_hand_card(900 + i as u32, card))
        .collect();
    g
}

fn events(game: &Game) -> Vec<&Event> {
    game.trace().expect("sealed").events().collect()
}

fn trace_len(game: &Game) -> usize {
    game.trace().expect("sealed").len()
}

#[test]
fn new_seals_the_trace_with_the_initial_lists() {
    let db = trace_db();
    let g = build_game(&db, [deck(FOLLOWER, 10), deck(DRAW_ONE, 10)], 1);
    let events = events(&g);
    assert!(
        events.iter().any(|event| matches!(
            event,
            Event::Enter {
                source: cardsim_core::EnterSource::Initial { .. },
                ..
            }
        )),
        "the initial lists are recorded"
    );
    assert!(
        events.iter().any(|event| matches!(
            event,
            Event::Random {
                class: cardsim_core::RandomClass::Constrained,
                ..
            }
        )),
        "the opening draws record the values they chose"
    );
    assert!(
        events.iter().any(|event| matches!(event, Event::Enter { zone, .. } if *zone == cardsim_core::ReserveZone::Hand)),
        "the opening hand is recorded"
    );
}

#[test]
fn seal_setup_declares_the_current_hand_and_deck() {
    let db = trace_db();
    let g = build_game(&db, [deck(FOLLOWER, 10), deck(FOLLOWER, 10)], 1);
    // 封をしていない盤面（`detach_with_seed` の結果）から始める。
    let mut g = g;
    g.detach_with_seed(3);
    assert!(!g.is_sealed());
    assert!(g.trace().is_none());
    g.seal_setup(&db).expect("initial states seal");
    assert!(g.is_sealed());
    assert_eq!(g.seal_setup(&db), Err(SetupError::AlreadySealed));
}

#[test]
fn seal_setup_refuses_a_changed_reserve_state() {
    let db = trace_db();
    let mut g = build_game(&db, [deck(FOLLOWER, 10), deck(FOLLOWER, 10)], 1);
    g.detach_with_seed(5);
    g.players[Seat::Second.index()].hand[0].state.atk_mod = 1;
    assert_eq!(
        g.seal_setup(&db),
        Err(SetupError::ChangedSetup {
            seat: Seat::Second,
            zone: cardsim_core::ReserveZone::Hand,
        })
    );
    assert!(!g.is_sealed(), "a refused setup does not seal");
}

#[test]
fn an_unsealed_board_records_nothing() {
    let db = trace_db();
    let mut g = build_game(&db, [deck(FOLLOWER, 30), deck(FOLLOWER, 30)], 1);
    g.detach_with_seed(11);
    g.step(&db, Action::EndTurn).expect("end the turn");
    assert!(g.trace().is_none());
    assert!(!g.is_sealed());
}

#[test]
fn drawing_is_recorded_as_a_drawn_enter() {
    let db = trace_db();
    let mut g = game(&db, &[DRAW_ONE, FOLLOWER]);
    let before = trace_len(&g);
    g.step(&db, Action::Play { hand: 0 })
        .expect("play the draw");
    let after = events(&g);
    let drawn: Vec<_> = after[before..]
        .iter()
        .filter(|event| {
            matches!(
                event,
                Event::Enter {
                    source: cardsim_core::EnterSource::Drawn { .. },
                    zone: cardsim_core::ReserveZone::Hand,
                    ..
                }
            )
        })
        .collect();
    assert_eq!(drawn.len(), 1, "the drawn card is one enter");
    let Event::Enter { cards, .. } = drawn[0] else {
        unreachable!()
    };
    assert_eq!(
        cards.known_to,
        SeatSet::of(Seat::First),
        "only the owner knows"
    );
}

#[test]
fn a_hand_pick_is_recorded_as_a_pick_and_the_mutation_points_into_it() {
    let db = trace_db();
    let mut g = game(&db, &[PICK_AND_COST_DOWN, FOLLOWER, DRAW_ONE]);
    g.step(&db, Action::Play { hand: 0 }).expect("play");
    assert_eq!(g.phase, cardsim_core::Phase::Choosing(Seat::First));
    g.step(&db, Action::Choose(cardsim_core::Pick::Hand(1)))
        .expect("choose a hand card");
    let events = events(&g);
    let pick = events
        .iter()
        .find_map(|event| match event {
            Event::Pick {
                by, picked, out, ..
            } => Some((by, picked, out)),
            _ => None,
        })
        .expect("a hand pick is recorded");
    assert_eq!(*pick.0, Picker::Player(Seat::First));
    assert_eq!(pick.1.known_to, SeatSet::of(Seat::First));
    let group = *pick.2;
    let mutation = events
        .iter()
        .find_map(|event| match event {
            Event::Mutate { at, op, .. } if *op == cardsim_core::ReserveMutation::AddCost(-1) => {
                Some(at)
            }
            _ => None,
        })
        .expect("the cost change is recorded");
    assert_eq!(
        *mutation,
        Selector::Group(group),
        "the mutation points into the pick"
    );
}

#[test]
fn a_random_hand_pick_is_recorded_as_a_pick_by_the_random() {
    let db = trace_db();
    let mut g = game(&db, &[RANDOM_AND_COST_DOWN, FOLLOWER, DRAW_ONE]);
    g.step(&db, Action::Play { hand: 0 }).expect("play");
    let events = events(&g);
    let pick = events
        .iter()
        .find_map(|event| match event {
            Event::Pick { by, from, .. } => Some((by, from)),
            _ => None,
        })
        .expect("the random hand pick is recorded");
    assert_eq!(*pick.0, Picker::Random(Seat::First));
    assert!(
        matches!(pick.1, Selector::Zone { zone, .. } if *zone == cardsim_core::ReserveZone::Hand)
    );
    let mutation = events
        .iter()
        .find_map(|event| match event {
            Event::Mutate { at, op, .. } if *op == cardsim_core::ReserveMutation::AddCost(-1) => {
                Some(at)
            }
            _ => None,
        })
        .expect("the cost change is recorded");
    assert!(
        matches!(mutation, Selector::Group(_)),
        "the mutation points into the pick: {mutation:?}"
    );
}

#[test]
fn the_random_classes_record_who_knows_the_result() {
    let db = trace_db();
    let mut g = game(&db, &[FOLLOWER]);
    // 初手を引く値が混ざらないように、封を解いてから今の盤面で封をする。
    g.detach_with_seed(1);
    g.seal_setup(&db).expect("the setup seals");
    let candidates = [
        cardsim_core::RandomValue::Card(cardsim_core::CardId::new(FOLLOWER)),
        cardsim_core::RandomValue::Card(cardsim_core::CardId::new(FOLLOWER + 1)),
        cardsim_core::RandomValue::Card(cardsim_core::CardId::new(FOLLOWER + 2)),
        cardsim_core::RandomValue::Card(cardsim_core::CardId::new(FOLLOWER + 3)),
        cardsim_core::RandomValue::Card(cardsim_core::CardId::new(FOLLOWER + 4)),
    ];
    g.random_public(&candidates);
    g.random_constrained(Seat::First, &candidates);
    g.random_private(Seat::Second, &candidates);
    let events = events(&g);
    let random: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            Event::Random { class, value, .. } => Some((*class, value.known_to)),
            _ => None,
        })
        .collect();
    assert_eq!(
        random,
        vec![
            (RandomClass::Public, SeatSet::ALL),
            (RandomClass::Constrained, SeatSet::NONE),
            (RandomClass::Private, SeatSet::of(Seat::Second)),
        ]
    );
}

#[test]
fn a_detached_board_is_not_sealed_even_after_playing() {
    let db = trace_db();
    let mut g = game(&db, &[DRAW_ONE, FOLLOWER]);
    let mut candidate = g.clone();
    candidate.detach_with_seed(1);
    candidate.step(&db, Action::Play { hand: 0 }).expect("play");
    assert!(candidate.trace().is_none());
    // 元の対局の記録はそのまま。
    let before = trace_len(&g);
    g.step(&db, Action::Play { hand: 0 }).expect("play");
    assert!(trace_len(&g) > before);
}

#[test]
fn every_selector_points_into_a_group_recorded_before_it() {
    // 積まれた当て先は、それより前の出来事が作ったまとまりだけを指す（記録の走査）。
    let db = trace_db();
    let mut g = game(
        &db,
        &[PICK_AND_COST_DOWN, RANDOM_AND_COST_DOWN, FOLLOWER, DRAW_ONE],
    );
    g.step(&db, Action::Play { hand: 0 }).expect("play");
    g.step(&db, Action::Choose(cardsim_core::Pick::Hand(1)))
        .expect("choose");
    for _ in 0..4 {
        if g.is_over() {
            break;
        }
        let actions = g.legal_actions(&db);
        g.step(&db, actions[0]).expect("a legal action");
    }
    let mut groups: Vec<cardsim_core::GroupRef> = Vec::new();
    let mut checked = 0usize;
    for event in events(&g) {
        let selectors: Vec<&Selector> = match event {
            Event::Enter { group, .. } => {
                groups.push(*group);
                Vec::new()
            }
            Event::Pick { from, out, .. } => {
                let from = vec![from];
                groups.push(*out);
                from
            }
            Event::Gathered { group, .. } => {
                groups.push(*group);
                Vec::new()
            }
            Event::Transform { out, .. } => {
                groups.push(*out);
                Vec::new()
            }
            Event::HandGroupQueued { group, .. } => {
                groups.push(*group);
                Vec::new()
            }
            Event::Mutate { at, .. } => vec![at],
            _ => Vec::new(),
        };
        for selector in selectors {
            checked += 1;
            match selector {
                Selector::Zone { .. } | Selector::Choice { .. } | Selector::FuseTarget { .. } => {}
                Selector::Group(group) => assert!(
                    groups.contains(group),
                    "the selector points into a later group: {group:?}"
                ),
                Selector::Element { group, .. } => assert!(
                    groups.contains(group),
                    "the selector points into a later group: {group:?}"
                ),
            }
        }
    }
    assert!(checked > 0, "the game must record selectors");
}

#[test]
fn a_fusion_target_is_not_its_own_material_candidate() {
    // 【融合】の対象が素材の条件にも適合する盤面。
    // 実際の候補からは対象自身が除かれ、記録の `Pick.from` も同じ集合になる（検証が食い違いを報告しない）。
    use cardsim_core::{FusionFilter, Tribes};
    const FUSE_CARD: u32 = 40;
    const MATERIAL: u32 = 41;
    let mut db = trace_db();
    db.insert(CardDef {
        id: CardId::new(FUSE_CARD),
        name: "fusing follower".to_string(),
        kind: CardKind::Follower,
        cost: 2,
        atk: 1,
        life: 1,
        abilities: vec![
            cardsim_core::Ability::new(Trigger::Fused, Effect::Draw(Value::Const(1))).choose(
                ChoiceFilter::FusionMaterial(FusionFilter::Kind {
                    kind: None,
                    class: None,
                    tribe: Tribes::NONE,
                }),
                9,
            ),
        ],
        ..Default::default()
    });
    db.insert(def(MATERIAL, CardKind::Follower, Vec::new()));
    let mut g = game(&db, &[FUSE_CARD, MATERIAL, FOLLOWER]);
    let fusing = g.player(Seat::First).hand[0].id;
    g.set_trace_verification(true);
    g.step(&db, Action::Fuse { hand: 0 }).expect("fuse");
    let candidates = g.legal_actions(&db);
    // 対象自身（手札の0番）は素材の候補にならない。
    assert!(!candidates.contains(&Action::Choose(cardsim_core::Pick::Hand(0))));
    g.step(&db, Action::Choose(cardsim_core::Pick::Hand(1)))
        .expect("choose the material");
    // 検証用の記録の真の候補に、融合するカード自身は入らない。
    let pick_index = events(&g)
        .iter()
        .position(|event| {
            matches!(event, Event::Pick { from, .. } if matches!(from, Selector::Choice { .. }))
        })
        .expect("the material pick is recorded");
    let truth = g
        .trace_verification()
        .iter()
        .find(|(index, _)| *index == pick_index)
        .map(|(_, truth)| truth.clone())
        .expect("the pick's true candidates are recorded");
    assert!(
        !truth.contains(&fusing),
        "the fusing card is not a candidate: {truth:?}"
    );
    assert!(
        truth.contains(&g.player(Seat::First).hand[1].id),
        "the material is a candidate: {truth:?}"
    );
    // 融合するカード自身は、種類だけが公開の `Pick` のまとまりとして除く [rule:fusion.revealed]。
    let (target_group, exclude) =
        events(&g)
            .into_iter()
            .fold((None, Vec::new()), |(target, exclude), event| match event {
                Event::Pick {
                    from: Selector::FuseTarget { card, .. },
                    out,
                    ..
                } => {
                    assert_eq!(*card, CardId::new(FUSE_CARD));
                    (Some(*out), exclude)
                }
                Event::Pick {
                    from: Selector::Choice { exclude, .. },
                    ..
                } => (target, exclude.clone()),
                _ => (target, exclude),
            });
    let target_group = target_group.expect("the fusing card is recorded as a pick");
    assert!(
        exclude.contains(&Selector::Group(target_group)),
        "the fusing card itself is excluded: {exclude:?}"
    );
    g.step(&db, Action::Choose(cardsim_core::Pick::Done))
        .expect("done");
    let fuse_mutation = events(&g)
        .into_iter()
        .find_map(|event| match event {
            Event::Mutate {
                at,
                op: cardsim_core::ReserveMutation::Fuse { .. },
            } => Some(at.clone()),
            _ => None,
        })
        .expect("the fusion is recorded");
    assert_eq!(fuse_mutation, Selector::Group(target_group));
}
