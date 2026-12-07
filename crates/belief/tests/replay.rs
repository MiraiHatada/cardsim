//! 真の値で `Trace` をたどり直すこと [arch:trace.replay]。

use cardsim_belief::{ReplayError, event_count, replay_truth};
use cardsim_core::{
    Action, CardDb, CardDef, CardId, CardKind, Event, Game, InstanceId, Latent, ReserveZone, Seat,
    SeatSet, Selector, SetupError, Trace,
};

const FOLLOWER: u32 = 1;
const DRAW_ONE: u32 = 2;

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
