//! 相手の手札の中身を変えても観測者向けの出力が変わらないことを確かめる。

use cardsim_core::effect::Target as EffectTarget;
use cardsim_core::moments::{Moment, ViewEvent};
use cardsim_core::{
    Ability, Action, Actor, CardDb, CardDef, CardId, CardKind, Effect, EvolutionKind,
    EvolutionMethod, Game, Keywords, Phase, Seat, Watch, Zone,
};

use crate::common::{build_game, deck, make_hand_card, make_unit_with_id, player_mut};
use crate::observer::{Numbers, observer_block};
use cardsim_core::effect::Event;

const HAND_TRIGGER: u32 = 901;
const HAND_PLAIN: u32 = 902;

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
            .any(|card| card.state.keywords.contains(Keywords::BANE)),
        "the hidden hand card gained bane"
    );
    assert!(
        without_trigger
            .player(Seat::First)
            .hand
            .iter()
            .all(|card| !card.state.keywords.contains(Keywords::BANE)),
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
