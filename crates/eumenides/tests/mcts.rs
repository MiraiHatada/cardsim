use cardsim_core::Timed;
use cardsim_core::{
    Ability, Action, CardDb, CardDef, CardId, CardKind, ChoiceFilter, Class, Effect, Evolution,
    Game, Held, InstanceId, Keywords, Outcome, Phase, ReserveCard, Seat, Target, Trigger, Unit,
    effect::Target as EffectTarget,
};
use cardsim_eumenides::{Agent, MctsAgent, MctsConfig, RandomAgent, Rollout, play_game};

/// テストが手で書くIDの下限。
const TEST_ID_BASE: u32 = 1 << 31;

/// テストの番号 `n` の個体ID。`Game::alloc_id` が1回の対局の中で振るIDは `1 << 31` に届かないので、エンジンのIDと重ならない。
fn test_id(n: u32) -> InstanceId {
    InstanceId(TEST_ID_BASE + n)
}

fn test_db() -> CardDb {
    let mut db = CardDb::new();
    let cards = [
        CardDef {
            id: CardId::new(1),
            name: "follower 1/1 cost 1".to_string(),
            class: Class::Neutral,
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            keywords: Keywords::NONE,
            ..Default::default()
        },
        CardDef {
            id: CardId::new(2),
            name: "follower 2/2 cost 2".to_string(),
            class: Class::Neutral,
            kind: CardKind::Follower,
            cost: 2,
            atk: 2,
            life: 2,
            keywords: Keywords::NONE,
            ..Default::default()
        },
        CardDef {
            id: CardId::new(3),
            name: "follower 3/3 cost 3 ward".to_string(),
            class: Class::Neutral,
            kind: CardKind::Follower,
            cost: 3,
            atk: 3,
            life: 3,
            keywords: Keywords::WARD,
            ..Default::default()
        },
        CardDef {
            id: CardId::new(4),
            name: "follower 4/4 cost 4".to_string(),
            class: Class::Neutral,
            kind: CardKind::Follower,
            cost: 4,
            atk: 4,
            life: 4,
            keywords: Keywords::NONE,
            ..Default::default()
        },
        CardDef {
            id: CardId::new(5),
            name: "ramp spell cost 2".to_string(),
            class: Class::Dragon,
            kind: CardKind::Spell,
            cost: 2,
            abilities: vec![Ability::new(Trigger::Spell, Effect::RaiseMaxPp(1))],
            ..Default::default()
        },
        CardDef {
            id: CardId::new(6),
            name: "deal 3 spell cost 2".to_string(),
            class: Class::Neutral,
            kind: CardKind::Spell,
            cost: 2,
            abilities: vec![
                Ability::new(
                    Trigger::Spell,
                    Effect::Damage(EffectTarget::Chosen(0), 3.into()),
                )
                .choose(ChoiceFilter::EnemyFollower, 1),
            ],
            ..Default::default()
        },
    ];
    for card in cards {
        db.insert(card);
    }
    db
}

fn make_deck(count: usize) -> Vec<CardId> {
    (0..count)
        .map(|i| CardId::new(((i % 6) + 1) as u32))
        .collect()
}

fn small_config() -> MctsConfig {
    MctsConfig {
        candidates: 2,
        iterations: 30,
        ..MctsConfig::default()
    }
}

#[test]
fn test_mcts_vs_random_completes_full_games() {
    let db = test_db();
    let deck = make_deck(30);

    for seed in [1, 7, 42] {
        let mut mcts = MctsAgent::new(seed, small_config());
        let mut random = RandomAgent::new(seed ^ 0x1234);
        let res = play_game(
            &db,
            [deck.clone(), deck.clone()],
            seed,
            &mut [&mut mcts, &mut random],
            10_000,
        );
        assert!(
            res.is_some(),
            "mcts vs random should finish for seed {seed}"
        );
        let (outcome, steps, turns) = res.unwrap();
        assert!(steps > 0);
        assert!(turns > 0);
        match outcome {
            Outcome::Win(_) | Outcome::Draw => {}
        }

        let mut random2 = RandomAgent::new(seed ^ 0x9999);
        let mut mcts2 = MctsAgent::new(
            seed,
            MctsConfig {
                rollout: Rollout::Random,
                ..small_config()
            },
        );
        let res2 = play_game(
            &db,
            [deck.clone(), deck.clone()],
            seed,
            &mut [&mut random2, &mut mcts2],
            10_000,
        );
        assert!(
            res2.is_some(),
            "random vs mcts should finish for seed {seed}"
        );
    }
}

#[test]
fn test_mcts_chooses_lethal_attack() {
    let db = test_db();
    let deck = make_deck(10);
    let mut game = Game::new(&db, [deck.clone(), deck], 1).unwrap();

    game.phase = Phase::Main(Seat::First);
    game.turn = 2;
    game.players[Seat::Second.index()].life = 3;

    // 自分の場に攻撃可能な4/4、手札にプレイ可能なカード、相手の場にフォロワーを用意する。
    // 相手リーダーへの攻撃で勝てるが、ほかの行動も選べる盤面にする。
    game.players[Seat::First.index()].max_pp = 2;
    game.players[Seat::First.index()].pp = 2;
    game.players[Seat::First.index()].hand = vec![ReserveCard::new(test_id(90), CardId::new(2))];
    game.players[Seat::First.index()].board.push(Unit {
        id: test_id(100),
        card: CardId::new(4),
        kind: CardKind::Follower,
        atk: 4,
        life: 4,
        max_life: 4,
        keywords: Keywords::NONE,
        atk_parts: Timed::settled(4),
        keyword_parts: Timed::settled(Keywords::NONE),
        evolution: Evolution::None,
        entered_turn: 1,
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
        copy_source: cardsim_core::InstanceId::NONE,
        board_loss: cardsim_core::BoardLoss::None,
        tribes: cardsim_core::Tribes::NONE,
    });
    game.players[Seat::Second.index()].board.push(Unit {
        id: test_id(200),
        card: CardId::new(2),
        kind: CardKind::Follower,
        atk: 2,
        life: 2,
        max_life: 2,
        keywords: Keywords::NONE,
        atk_parts: Timed::settled(2),
        keyword_parts: Timed::settled(Keywords::NONE),
        evolution: Evolution::None,
        entered_turn: 1,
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
        copy_source: cardsim_core::InstanceId::NONE,
        board_loss: cardsim_core::BoardLoss::None,
        tribes: cardsim_core::Tribes::NONE,
    });
    // 盤面を直接書いたので、今を初期状態にする。経歴の合わない盤面は候補を作れない。
    game.detach_with_seed(1);
    game.seal_setup(&db).unwrap();

    let lethal = Action::Attack {
        attacker: 0,
        target: Target::Leader,
    };
    let actions = game.legal_actions(&db);
    assert!(actions.len() > 1);
    assert!(actions.contains(&lethal));

    let mut mcts = MctsAgent::new(42, small_config());
    let chosen = mcts.act(&db, &game);
    assert_eq!(chosen, lethal, "mcts should choose the lethal attack");
}

#[test]
fn test_mcts_determinism_and_mulligan() {
    let db = test_db();
    let deck = make_deck(15);
    let mut game = Game::new(&db, [deck.clone(), deck], 5).unwrap();

    // マリガンの規則（コスト4以上を入れ替える）を確かめる。
    let p = &mut game.players[Seat::First.index()];
    p.hand[0] = ReserveCard::new(p.hand[0].id, CardId::new(1));
    p.hand[1] = ReserveCard::new(p.hand[1].id, CardId::new(4));
    p.hand[2] = ReserveCard::new(p.hand[2].id, CardId::new(2));
    p.hand[3] = ReserveCard::new(p.hand[3].id, CardId::new(4));
    let mut m0 = MctsAgent::new(100, small_config());
    assert_eq!(m0.act(&db, &game), Action::Mulligan { swap: 0b1010 });

    // 合法手が複数ある `Phase::Main` へ進める。
    game.step(&db, Action::Mulligan { swap: 0 }).unwrap();
    game.step(&db, Action::Mulligan { swap: 0 }).unwrap();
    game.players[Seat::First.index()].max_pp = 3;
    game.players[Seat::First.index()].pp = 3;
    game.players[Seat::First.index()].hand = vec![
        ReserveCard::new(test_id(500), CardId::new(1)),
        ReserveCard::new(test_id(501), CardId::new(2)),
        ReserveCard::new(test_id(502), CardId::new(3)),
    ];
    assert!(game.legal_actions(&db).len() > 1);

    let snapshot = game.clone();
    let mut m1 = MctsAgent::new(777, small_config());
    let mut m2 = MctsAgent::new(777, small_config());

    let a1 = m1.act(&db, &game);
    let a2 = m2.act(&db, &game);
    assert_eq!(
        a1, a2,
        "same seed and state must produce identical MCTS action"
    );
    assert_eq!(game, snapshot, "act must not mutate game state");
}
