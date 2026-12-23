//! 真の値で `Trace` をたどり直すこと。

use cardsim_belief::{Hypothesis, PlayerKnowledge, ReplayError, event_count, replay_truth};
use cardsim_core::effect;
use cardsim_core::{
    Action, Actor, CardDb, CardDef, CardId, CardKind, Event, Game, InstanceId, Latent,
    ReserveMutation, ReserveZone, Seat, SeatSet, Selector, SetupError, Trace, Watch, Zone,
};

mod common;

const FOLLOWER: u32 = 1;
const DRAW_ONE: u32 = 2;
const BUFF_HAND: u32 = 3;
const HAND_DISCOUNT: u32 = 4;
const HAND_TO_DECK: u32 = 5;

fn db() -> CardDb {
    let mut db = CardDb::new();
    for card in [
        CardDef {
            id: CardId::new(FOLLOWER),
            name: "replay test follower".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            ..Default::default()
        },
        CardDef {
            id: CardId::new(DRAW_ONE),
            name: "replay test draw".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            atk: 0,
            life: 0,
            abilities: vec![cardsim_core::Ability::new(
                cardsim_core::Trigger::Spell,
                cardsim_core::Effect::Draw(cardsim_core::Value::Const(1)),
            )],
            ..Default::default()
        },
        CardDef {
            id: CardId::new(BUFF_HAND),
            name: "replay test hand buff".to_string(),
            kind: CardKind::Spell,
            cost: 0,
            abilities: vec![cardsim_core::Ability::new(
                cardsim_core::Trigger::Spell,
                cardsim_core::Effect::Buff(cardsim_core::effect::Target::AllyHandCards, 1, 0),
            )],
            ..Default::default()
        },
        CardDef {
            id: CardId::new(HAND_DISCOUNT),
            name: "replay test hand discount".to_string(),
            kind: CardKind::Follower,
            cost: 3,
            atk: 1,
            life: 1,
            abilities: vec![cardsim_core::Ability::new(
                Watch::on(effect::Event::Played)
                    .by(Actor::Ally)
                    .at(Zone::HAND),
                cardsim_core::Effect::ModifyCostUntilEndOfTurn(
                    cardsim_core::effect::Target::This,
                    -1,
                ),
            )],
            ..Default::default()
        },
        CardDef {
            id: CardId::new(HAND_TO_DECK),
            name: "replay test hand to deck".to_string(),
            kind: CardKind::Spell,
            cost: 0,
            abilities: vec![cardsim_core::Ability::new(
                cardsim_core::Trigger::Spell,
                cardsim_core::Effect::HandAllToDeck,
            )],
            ..Default::default()
        },
    ] {
        db.insert(card);
    }
    db
}

fn deck(card: u32, n: usize) -> Vec<CardId> {
    vec![CardId::new(card); n]
}

/// 手札（並び・ID・`CardId`・`ReserveState`）とデッキ（IDの集まり）が実際の盤面と一致することを確かめる。
fn check(db: &CardDb, game: &Game) {
    let trace = game.trace().expect("a sealed game");
    let reserves = replay_truth(db, trace).expect("the trace replays");
    for seat in [Seat::First, Seat::Second] {
        let actual = game.player(seat);
        assert_eq!(
            reserves[seat.index()].hand,
            actual.hand,
            "{seat:?}: the replayed hand matches"
        );
        let mut replayed = reserves[seat.index()].deck.clone();
        replayed.sort_by_key(|h| h.id.0);
        let mut wanted = actual.deck.cards().to_vec();
        wanted.sort_by_key(|h| h.id.0);
        assert_eq!(replayed, wanted, "{seat:?}: the replayed deck matches");
    }
    assert_eq!(event_count(trace), trace.len());
}

/// 操作を適用できないカードも記録の当て先に含まれ、たどり直しと信念の検査が通る。
#[test]
fn a_mutation_that_cannot_change_a_chosen_card_still_replays() {
    let db = db();
    // 後攻の手札からフォロワーとスペルを選ぶが、+1/+0はフォロワーにだけ適用できる。
    let mut game = common::world(
        &db,
        &[],
        &[FOLLOWER; 6],
        &[BUFF_HAND, FOLLOWER, DRAW_ONE],
        &[FOLLOWER, FOLLOWER, FOLLOWER],
        1,
    );
    game.set_trace_verification(true);
    common::end_turn(&mut game, &db);
    common::play(&mut game, &db, Seat::Second, BUFF_HAND);
    let hand_ids: Vec<InstanceId> = game
        .player(Seat::Second)
        .hand
        .iter()
        .map(|h| h.id)
        .collect();
    let trace = game.trace().expect("sealed");
    let events: Vec<Event> = trace.events().cloned().collect();
    let target = trace
        .verification()
        .iter()
        .find_map(|(index, ids)| {
            matches!(
                &events[*index],
                Event::Mutate {
                    op: ReserveMutation::Buff { .. },
                    ..
                }
            )
            .then(|| ids.clone())
        })
        .expect("the buff is recorded with its true target");
    assert_eq!(
        target, hand_ids,
        "the target is the chosen hand cards, including the spell that the buff cannot change"
    );
    check(&db, &game);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let report = cardsim_belief::check(&db, &knowledge, &truth);
    assert!(report.passed(), "{report:?}");
}

/// 能力を持つ手札のカードが処理待ちの間にデッキへ戻っても、再生したデッキのコストは実際の解決結果と一致する [rule:in-hand.held-at-resolve]。
#[test]
fn a_hand_ability_replays_onto_a_card_returned_to_the_deck() {
    let db = db();
    let mut game = common::world(
        &db,
        &[HAND_DISCOUNT, HAND_TO_DECK],
        &[FOLLOWER; 10],
        &[],
        &[FOLLOWER; 10],
        1,
    );
    game.set_trace_verification(true);
    common::play(&mut game, &db, Seat::First, HAND_TO_DECK);

    let me = game.player(Seat::First);
    let card = me
        .deck
        .iter()
        .find(|h| h.card() == CardId::new(HAND_DISCOUNT))
        .expect("the discounted card returned to the deck");
    assert_eq!(
        cardsim_core::state::deck_card_cost(card, db.get(card.card())),
        2,
        "the hand ability lowers the deck card's cost"
    );
    check(&db, &game);
    let knowledge = PlayerKnowledge::observe(&game, Seat::Second).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::Second).expect("sealed");
    let report = cardsim_belief::check(&db, &knowledge, &truth);
    assert!(report.passed(), "{report:?}");
}

#[test]
fn a_played_game_replays_to_the_actual_hand_and_deck() {
    let db = db();
    let mut game = Game::new(&db, [deck(FOLLOWER, 20), deck(DRAW_ONE, 20)], 3).expect("setup");
    check(&db, &game);
    game.step(&db, Action::Mulligan { swap: 0b1010 })
        .expect("mulligan");
    check(&db, &game);
    game.step(&db, Action::Mulligan { swap: 0b0101 })
        .expect("mulligan");
    check(&db, &game);
    // 数ターン、安全な行動だけで進める。
    for _ in 0..6 {
        if game.is_over() {
            break;
        }
        let actions = game.legal_actions(&db);
        let action = actions
            .iter()
            .copied()
            .find(|action| *action == Action::EndTurn)
            .unwrap_or(actions[0]);
        game.step(&db, action).expect("a legal action");
        check(&db, &game);
    }
}

#[test]
fn a_board_declared_by_seal_setup_replays_to_itself() {
    let db = db();
    let mut game = Game::new(&db, [deck(FOLLOWER, 10), deck(DRAW_ONE, 10)], 1).expect("setup");
    game.detach_with_seed(2);
    assert!(game.trace().is_none());
    game.seal_setup(&db).expect("initial states seal");
    check(&db, &game);
}

#[test]
fn a_leave_of_a_missing_instance_is_an_error() {
    // 記録が指す個体が、たどり直した盤面に無い。
    let mut trace = Trace::new();
    trace.push(Event::Leave {
        seat: Seat::First,
        to: cardsim_core::LeaveTo::Cemetery,
        from: ReserveZone::Hand,
        played: None,
        cards: Latent::new(vec![InstanceId(99)], SeatSet::ALL),
        kinds: Latent::new(vec![CardId::new(1)], SeatSet::ALL),
    });
    assert_eq!(
        replay_truth(&db(), &trace),
        Err(ReplayError::MissingInstance(InstanceId(99)))
    );
}

#[test]
fn a_copy_without_a_source_is_an_error() {
    let mut trace = Trace::new();
    let group = trace.alloc_group();
    trace.push(Event::Enter {
        group,
        seat: Seat::First,
        zone: ReserveZone::Hand,
        at: 0,
        source: cardsim_core::EnterSource::CopyOf {
            from: Selector::Zone {
                seat: Seat::First,
                zone: ReserveZone::Hand,
                filter: Box::new(cardsim_core::CardFilter::ANY),
            },
            of: Latent::new(vec![InstanceId(7)], SeatSet::ALL),
        },
        // 入った個体のIDと、コピー元の個体のIDを対応させる。
        cards: Latent::new(vec![InstanceId(8)], SeatSet::ALL),
    });
    assert_eq!(
        replay_truth(&db(), &trace),
        Err(ReplayError::MissingCopySource(InstanceId(7)))
    );
}

#[test]
fn sealing_twice_is_refused() {
    let db = db();
    let mut game = Game::new(&db, [deck(FOLLOWER, 10), deck(FOLLOWER, 10)], 1).expect("setup");
    assert_eq!(game.seal_setup(&db), Err(SetupError::AlreadySealed));
}
