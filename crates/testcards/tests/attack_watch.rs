//! 攻撃を見張るクレストと場のフォロワーの解決順 [rule:resolve.same-trigger-order]。

use cardsim_core::Timed;
use cardsim_core::{
    Action, BoardLoss, CardId, Crest, Evolution, Game, Held, InstanceId, Keywords, Phase, Seat,
    Target, Tribes, Unit,
};

fn test_id(n: u32) -> InstanceId {
    InstanceId((1 << 31) + n)
}

fn unit(
    id: u32,
    card: CardId,
    kind: cardsim_core::CardKind,
    atk: i32,
    life: i32,
    tribes: Tribes,
) -> Unit {
    Unit {
        id: test_id(id),
        card,
        kind,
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

/// 同じ攻撃を見張る能力は、クレスト、場のフォロワーの順に積む。
/// 攻撃したフォロワーは、1ダメージを受ける前に体力が1上がれば生き残る。
#[test]
fn a_field_follower_attack_watcher_works_after_the_crest_watcher() {
    let db = cardsim_testcards::db();
    let [sword, _] = cardsim_testcards::decks();
    let deck = sword.ids();
    let mut game = Game::new(&db, [deck.clone(), deck], 1).expect("valid decks");
    game.step(&db, Action::Mulligan { swap: 0 })
        .expect("first mulligan");
    game.step(&db, Action::Mulligan { swap: 0 })
        .expect("second mulligan");
    assert_eq!(game.phase, Phase::Main(Seat::First));

    let me = &mut game.players[Seat::First.index()];
    me.life = 15;
    me.board = vec![
        unit(
            1,
            cardsim_testcards::TOKEN,
            cardsim_core::CardKind::Follower,
            1,
            1,
            Tribes::from_id(1),
        ),
        unit(
            2,
            cardsim_testcards::ATTACK_WATCH_FOLLOWER,
            cardsim_core::CardKind::Follower,
            1,
            3,
            Tribes::NONE,
        ),
    ];
    me.leader_area.crests = vec![Crest {
        id: test_id(3),
        card: cardsim_testcards::ATTACK_WATCH_CREST,
        countdown: None,
        once_used: false,
        options_used: 0,
        seq_step: 0,
    }];

    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Leader,
        },
    )
    .expect("attack");

    let me = &game.players[Seat::First.index()];
    assert_eq!(me.life, 18, "the field follower's heal works");
    let attacker = &me.board[0];
    assert!(
        !attacker.is_dead(),
        "the crest buff keeps the attacker alive"
    );
    assert_eq!((attacker.life, attacker.max_life), (1, 2));
    assert_eq!(
        game.players[Seat::Second.index()].life,
        19,
        "the attacker survives to deal combat damage"
    );
}
