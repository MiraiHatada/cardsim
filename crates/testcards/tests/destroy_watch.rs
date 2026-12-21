//! 場のフォロワーの「味方の他のフォロワーが破壊されたとき」の見張り。

use cardsim_core::Timed;
use cardsim_core::{
    Action, BoardLoss, CardId, Evolution, Game, Held, InstanceId, Keywords, Phase, Seat, Target,
    Tribes, Unit,
};

fn test_id(n: u32) -> InstanceId {
    InstanceId((1 << 31) + n)
}

fn unit(id: u32, card: CardId, atk: i32, life: i32, tribes: Tribes) -> Unit {
    Unit {
        id: test_id(id),
        card,
        kind: cardsim_core::CardKind::Follower,
        atk,
        life,
        max_life: life,
        keywords: Keywords::NONE,
        atk_parts: Timed::settled(atk),
        keyword_parts: Timed::settled(Keywords::NONE),
        evolution: Evolution::None,
        entered_turn: 0,
        destroyed: false,
        attacks: 0,
        countdown: None,
        sigils: 0,
        fused_kinds: 0,
        engage_used: false,
        once_used: false,
        options_used: 0,
        seq_step: 0,
        granted: Vec::new(),
        held: Held::ALL,
        hand_granted: 0,
        fused_public: false,
        copy_source: InstanceId::NONE,
        board_loss: BoardLoss::None,
        tribes,
    }
}

/// 相手ターンでも、味方のフォロワーの破壊を見張る能力が働く。
#[test]
fn another_ally_destroyed_watch_reaches_the_follower_on_the_field() {
    let db = cardsim_testcards::db();
    let [sword, _] = cardsim_testcards::decks();
    let deck = sword.ids();
    let mut game = Game::new(&db, [deck.clone(), deck], 1).expect("valid decks");
    game.step(&db, Action::Mulligan { swap: 0 })
        .expect("first mulligan");
    game.step(&db, Action::Mulligan { swap: 0 })
        .expect("second mulligan");
    assert_eq!(game.phase, Phase::Main(Seat::First));

    game.turn = 8;
    game.phase = Phase::Main(Seat::Second);
    let first = &mut game.players[Seat::First.index()];
    first.board = vec![
        unit(1, cardsim_testcards::TOKEN, 1, 1, Tribes::from_id(1)),
        unit(
            2,
            cardsim_testcards::ALLY_DESTROYED_WATCH,
            1,
            3,
            Tribes::NONE,
        ),
    ];
    let second = &mut game.players[Seat::Second.index()];
    second.board = vec![unit(3, cardsim_testcards::TOKEN, 2, 2, Tribes::from_id(1))];

    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Follower(0),
        },
    )
    .expect("the ally follower is destroyed");

    let watcher = &game.players[Seat::First.index()].board[0];
    assert_eq!(watcher.card, cardsim_testcards::ALLY_DESTROYED_WATCH);
    assert_eq!(
        (watcher.atk, watcher.life, watcher.max_life),
        (2, 4, 4),
        "the watcher grew when another ally was destroyed"
    );
}
