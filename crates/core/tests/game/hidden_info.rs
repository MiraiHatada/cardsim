//! 相手の手札の中身を変えても観測者向けの出力が変わらないことを確かめる。

use cardsim_core::effect::Target as EffectTarget;
use cardsim_core::moments::{Moment, ViewEvent};
use cardsim_core::{
    Ability, Action, Actor, CardDb, CardDef, CardId, CardKind, Effect, EvolutionKind,
    EvolutionMethod, Game, Keywords, Phase, Seat, Watch, Zone,
};

use crate::common::{build_game, deck, make_hand_card, make_unit_with_id, player_mut};
use crate::observer::{Numbers, observer_block, render_trace_event};
use cardsim_core::effect::Event;

const HAND_TRIGGER: u32 = 901;
const HAND_PLAIN: u32 = 902;
const HAND_ACTING: u32 = 903;

fn hidden_db() -> CardDb {
    let mut db = crate::common::db();
    // (card:10302110) と同じ手札の能力を持つカードを、能力のないカードと比べる。
    db.insert(CardDef {
        id: CardId::new(HAND_TRIGGER),
        name: "hidden hand trigger".to_string(),
        kind: CardKind::Follower,
        cost: 2,
        atk: 1,
        life: 3,
        keywords: Keywords::WARD,
        abilities: vec![Ability::new(
            Watch::on(Event::Evolved {
                kind: EvolutionKind::SuperEvolved,
                method: EvolutionMethod::Either,
            })
            .by(Actor::Enemy)
            .at(Zone::HAND)
            .kind(CardKind::Follower),
            Effect::Grant(EffectTarget::This, Keywords::BANE.into()),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(HAND_PLAIN),
        name: "hidden hand plain".to_string(),
        kind: CardKind::Follower,
        cost: 2,
        atk: 1,
        life: 3,
        keywords: Keywords::WARD,
        ..Default::default()
    });
    db
}

fn setup(db: &CardDb, hand_card: u32) -> (Game, Vec<Moment>, usize) {
    let mut game = build_game(db, [deck(1, 40), deck(1, 40)], 1);
    let first = player_mut(&mut game, Seat::First);
    first.hand = vec![make_hand_card(500, hand_card)];
    let unit_id = game.alloc_id();
    let second = player_mut(&mut game, Seat::Second);
    second.board.push(make_unit_with_id(
        unit_id,
        1,
        CardKind::Follower,
        1,
        3,
        Keywords::NONE,
        0,
    ));
    second.turns_taken = 6;
    second.sep = 2;
    second.pp = 10;
    second.max_pp = 10;
    game.phase = Phase::Main(Seat::Second);
    game.turn = 8;
    let trace_start = game.trace().map_or(0, cardsim_core::Trace::len);
    let moments = game
        .step_recording(db, Action::SuperEvolve { unit: 0 })
        .expect("super evolve");
    (game, moments, trace_start)
}

fn view(game: &Game, moments: &[Moment], trace_start: usize, observer: Seat) -> String {
    let db = hidden_db();
    let mut numbers = Numbers::new();
    observer_block(observer, game, &db, moments, trace_start, &mut numbers)
}

#[test]
fn the_opponents_hand_content_does_not_change_the_view_of_the_super_evolving_player() {
    let db = hidden_db();
    let (with_trigger, moments_with, trace_with) = setup(&db, HAND_TRIGGER);
    let (without_trigger, moments_without, trace_without) = setup(&db, HAND_PLAIN);

    // 観測者の出力を比べる前に、手札の能力が片方の局面でだけ働いたことを確かめる。
    let fired_with = moments_with.iter().any(|moment| {
        matches!(
            moment.event,
            ViewEvent::AbilityFired { card, .. } if card == CardId::new(HAND_TRIGGER)
        )
    });
    let fired_without = moments_without.iter().any(|moment| {
        matches!(
            moment.event,
            ViewEvent::AbilityFired { card, .. } if card == CardId::new(HAND_TRIGGER)
        )
    });
    assert!(fired_with, "the hidden hand ability fires");
    assert!(!fired_without, "the plain hand has no such ability");
    assert!(
        with_trigger
            .player(Seat::First)
            .hand
            .iter()
            .any(|card| card.state().keywords.contains(Keywords::BANE)),
        "the hidden hand card gained bane"
    );
    assert!(
        without_trigger
            .player(Seat::First)
            .hand
            .iter()
            .all(|card| !card.state().keywords.contains(Keywords::BANE)),
        "the plain hand card did not gain bane"
    );

    let seen_with = view(&with_trigger, &moments_with, trace_with, Seat::Second);
    let seen_without = view(
        &without_trigger,
        &moments_without,
        trace_without,
        Seat::Second,
    );
    assert_eq!(
        seen_with, seen_without,
        "the super-evolving player must not see the opponent's hand content or its ability"
    );
}

/// 手札の中身だけが違う2つの盤面で、相手から見える手札のグループの数・順・起点は同じ。
#[test]
fn hand_groups_seen_by_the_opponent_keep_their_count_order_and_origin() {
    let db = hidden_db();
    let (with_trigger, _, trace_with) = setup(&db, HAND_TRIGGER);
    let (without_trigger, _, trace_without) = setup(&db, HAND_PLAIN);
    assert_eq!(
        with_trigger.player(Seat::First).hand[0].card(),
        CardId::new(HAND_TRIGGER)
    );
    assert_eq!(
        without_trigger.player(Seat::First).hand[0].card(),
        CardId::new(HAND_PLAIN)
    );
    let visible_groups = |game: &Game, trace_start: usize| -> Vec<String> {
        let mut numbers = Numbers::new();
        game.trace()
            .expect("the game is sealed")
            .events()
            .skip(trace_start)
            .filter_map(|event| render_trace_event(event, Seat::Second, &mut numbers))
            .filter(|line| line.starts_with("HandGroupQueued"))
            .collect()
    };
    let with_groups = visible_groups(&with_trigger, trace_with);
    let without_groups = visible_groups(&without_trigger, trace_without);
    assert_eq!(
        with_groups.len(),
        2,
        "the own and opponent hand groups are both queued"
    );
    assert!(
        with_groups[0].contains("controller=Second")
            && with_groups[0].contains("origin=AllyEvolved"),
        "the turn player's own hand group comes first: {}",
        with_groups[0]
    );
    assert!(
        with_groups[1].contains("controller=First")
            && with_groups[1].contains("origin=EnemySuperEvolved"),
        "the opponent's hand group comes second: {}",
        with_groups[1]
    );
    assert_eq!(
        with_groups, without_groups,
        "the opponent sees the same hand groups regardless of the hidden hand content"
    );
}

/// 手札で働く能力は、盤面を変える場合でも段と変化の出来事を持ち主だけに知らせる [rule:visible.hand-events]。
#[test]
fn the_section_of_a_hand_ability_and_what_it_changes_are_known_only_to_the_owner() {
    let mut db = hidden_db();
    let mut acting = db.get(CardId::new(HAND_TRIGGER)).clone();
    acting.id = CardId::new(HAND_ACTING);
    acting.abilities[0].effect = Effect::Seq(vec![
        Effect::Buff(EffectTarget::AllyFollowers, 1, 1),
        Effect::Grant(EffectTarget::AllyFollowers, Keywords::RUSH.into()),
    ]);
    db.insert(acting);
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
    let own_id = game.alloc_id();
    let first = player_mut(&mut game, Seat::First);
    first.hand = vec![make_hand_card(500, HAND_ACTING)];
    first.board.push(make_unit_with_id(
        own_id,
        1,
        CardKind::Follower,
        1,
        1,
        Keywords::NONE,
        0,
    ));
    let evolving_id = game.alloc_id();
    let second = player_mut(&mut game, Seat::Second);
    second.board.push(make_unit_with_id(
        evolving_id,
        1,
        CardKind::Follower,
        1,
        3,
        Keywords::NONE,
        0,
    ));
    second.turns_taken = 6;
    second.sep = 2;
    game.phase = Phase::Main(Seat::Second);
    game.turn = 8;
    let moments = game
        .step_recording(&db, Action::SuperEvolve { unit: 0 })
        .expect("super evolve");
    let of_the_hand_ability = |moment: &&Moment| {
        matches!(
            moment.event,
            ViewEvent::AbilityFired { card, .. } | ViewEvent::AbilityEnded { card, .. }
                if card == CardId::new(HAND_ACTING)
        ) || matches!(
            moment.event,
            ViewEvent::StatsChanged { unit, .. } | ViewEvent::KeywordsChanged { unit, .. }
                if unit == own_id
        )
    };
    let hidden: Vec<&Moment> = moments.iter().filter(of_the_hand_ability).collect();
    assert_eq!(
        hidden.len(),
        4,
        "the start, the stats, the keywords and the end"
    );
    for moment in hidden {
        assert!(
            moment.known_to.contains(Seat::First) && !moment.known_to.contains(Seat::Second),
            "{:?} is known only to the owner",
            moment.event
        );
    }
}
