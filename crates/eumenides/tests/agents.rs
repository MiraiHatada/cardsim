use cardsim_core::Timed;
use cardsim_core::{
    Ability, Action, CardDb, CardDef, CardId, CardKind, ChoiceFilter, Class, Effect, Evolution,
    Game, Held, InstanceId, Keywords, Outcome, Phase, Pick, ReserveCard, Seat, Target, Trigger,
    Unit, effect::Target as EffectTarget,
};
use cardsim_eumenides::{Agent, GreedyAgent, RandomAgent, play_game};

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
        CardDef {
            id: CardId::new(7),
            name: "amulet cost 1".to_string(),
            class: Class::Neutral,
            kind: CardKind::Amulet,
            cost: 1,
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
        .map(|i| CardId::new(((i % 4) + 1) as u32))
        .collect()
}

#[test]
fn test_play_game_random_agents_terminates() {
    let db = test_db();
    let deck = make_deck(30);

    for seed in [1, 42, 100, 2026] {
        let mut a0 = RandomAgent::new(seed);
        let mut a1 = RandomAgent::new(seed ^ 0x5a5a);
        let res = play_game(
            &db,
            [deck.clone(), deck.clone()],
            seed,
            &mut [&mut a0, &mut a1],
            10_000,
        );
        assert!(res.is_some(), "random game should finish for seed {seed}");
        let (outcome, steps, turns) = res.unwrap();
        assert!(steps > 0);
        assert!(turns > 0);
        match outcome {
            Outcome::Win(_) | Outcome::Draw => {}
        }
    }
}

#[test]
fn test_greedy_vs_random_always_legal_and_finishes() {
    let db = test_db();
    let deck = make_deck(30);

    for seed in [10, 20, 30] {
        let mut greedy = GreedyAgent::new(seed);
        let mut random = RandomAgent::new(seed ^ 0x1234);
        let res = play_game(
            &db,
            [deck.clone(), deck.clone()],
            seed,
            &mut [&mut greedy, &mut random],
            10_000,
        );
        assert!(
            res.is_some(),
            "greedy vs random should finish for seed {seed}"
        );

        let mut random2 = RandomAgent::new(seed ^ 0x9999);
        let mut greedy2 = GreedyAgent::new(seed);
        let res2 = play_game(
            &db,
            [deck.clone(), deck.clone()],
            seed,
            &mut [&mut random2, &mut greedy2],
            10_000,
        );
        assert!(
            res2.is_some(),
            "random vs greedy should finish for seed {seed}"
        );
    }
}

#[test]
fn test_greedy_chooses_lethal_attack() {
    let db = test_db();
    let deck = make_deck(10);
    let mut game = Game::new(&db, [deck.clone(), deck], 1).unwrap();

    // `Phase::Main(Seat::First)` にする。
    game.phase = Phase::Main(Seat::First);
    game.turn = 2;

    // 相手の体力を3にする。
    game.players[Seat::Second.index()].life = 3;

    // 攻撃力4のフォロワーを `Seat::First` の場に置く。`entered_turn=1` なので攻撃できる。
    let unit = Unit {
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
    };
    game.players[Seat::First.index()].board.push(unit);

    let actions = game.legal_actions(&db);
    assert!(actions.contains(&Action::Attack {
        attacker: 0,
        target: Target::Leader,
    }));

    let mut greedy = GreedyAgent::new(42);
    let chosen = greedy.act(&db, &game);
    assert_eq!(
        chosen,
        Action::Attack {
            attacker: 0,
            target: Target::Leader,
        },
        "greedy should choose the lethal attack"
    );
}

#[test]
fn test_greedy_act_deterministic_and_game_unchanged() {
    let db = test_db();
    let deck = make_deck(10);
    let game = Game::new(&db, [deck.clone(), deck], 1).unwrap();

    let initial_deck_len_first = game.player(Seat::First).deck.len();
    let initial_deck_len_second = game.player(Seat::Second).deck.len();

    let mut g1 = GreedyAgent::new(777);
    let mut g2 = GreedyAgent::new(777);

    let action1 = g1.act(&db, &game);
    let action2 = g2.act(&db, &game);

    assert_eq!(
        action1, action2,
        "act must be deterministic for identical seeds and states"
    );

    assert_eq!(game.player(Seat::First).deck.len(), initial_deck_len_first);
    assert_eq!(
        game.player(Seat::Second).deck.len(),
        initial_deck_len_second
    );
}

#[test]
fn test_greedy_mulligan_logic() {
    let db = test_db();
    let deck = make_deck(10);
    let mut game = Game::new(&db, [deck.clone(), deck], 1).unwrap();

    assert_eq!(game.phase, Phase::Mulligan(Seat::First));
    let p = &mut game.players[Seat::First.index()];
    p.hand[0] = ReserveCard::new(p.hand[0].id, CardId::new(1)); // 残す（ビット0 = 0）
    p.hand[1] = ReserveCard::new(p.hand[1].id, CardId::new(2)); // 残す（ビット1 = 0）
    p.hand[2] = ReserveCard::new(p.hand[2].id, CardId::new(4)); // 入れ替える（ビット2 = 1）
    p.hand[3] = ReserveCard::new(p.hand[3].id, CardId::new(4)); // 入れ替える（ビット3 = 1）

    let mut greedy = GreedyAgent::new(42);
    let action = greedy.act(&db, &game);
    assert_eq!(action, Action::Mulligan { swap: 12 });
}

#[test]
fn test_greedy_picks_ramp_spell_over_end_turn() {
    let db = test_db();
    let deck = make_deck(10);
    let mut game = Game::new(&db, [deck.clone(), deck], 1).unwrap();

    game.phase = Phase::Main(Seat::First);
    game.turn = 3;

    let p = &mut game.players[Seat::First.index()];
    p.max_pp = 2;
    p.pp = 2;
    p.hand = vec![ReserveCard::new(test_id(100), CardId::new(5))];

    // 盤面を直接書いたので、今を初期状態にする。経歴の合わない盤面は候補を作れない。
    game.detach_with_seed(1);
    game.seal_setup(&db).unwrap();

    let actions = game.legal_actions(&db);
    assert_eq!(actions, vec![Action::Play { hand: 0 }, Action::EndTurn]);

    let mut greedy = GreedyAgent::new(42);
    assert_eq!(greedy.act(&db, &game), Action::Play { hand: 0 });
}

#[test]
fn test_greedy_plays_targeted_removal_spell_over_end_turn() {
    let db = test_db();
    let deck = make_deck(10);
    let mut game = Game::new(&db, [deck.clone(), deck], 1).unwrap();

    game.phase = Phase::Main(Seat::First);
    game.turn = 3;

    let p = &mut game.players[Seat::First.index()];
    p.max_pp = 2;
    p.pp = 2;
    p.hand = vec![ReserveCard::new(test_id(100), CardId::new(6))];

    game.players[Seat::Second.index()].board.push(Unit {
        id: test_id(200),
        card: CardId::new(3),
        kind: CardKind::Follower,
        atk: 3,
        life: 3,
        max_life: 3,
        keywords: Keywords::WARD,
        atk_parts: Timed::settled(3),
        keyword_parts: Timed::settled(Keywords::WARD),
        evolution: Evolution::None,
        entered_turn: 2,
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

    let actions = game.legal_actions(&db);
    assert_eq!(actions, vec![Action::Play { hand: 0 }, Action::EndTurn]);

    let mut greedy = GreedyAgent::new(42);
    let action = greedy.act(&db, &game);
    assert_eq!(action, Action::Play { hand: 0 });

    game.step(&db, action).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    assert_eq!(greedy.act(&db, &game), Action::Choose(Pick::Enemy(0)));
}

// 「ターン終了まで」の攻撃力とキーワードは盤面に残る強さとして評価しない。
#[test]
fn test_evaluate_ignores_until_end_of_turn_parts() {
    let db = test_db();
    let deck = make_deck(10);
    let mut game = Game::new(&db, [deck.clone(), deck], 1).unwrap();
    game.phase = Phase::Main(Seat::First);
    let unit = |atk: i32, keywords: Keywords, timed: &[(Seat, i32, Keywords)]| {
        let mut atk_parts = Timed::settled(atk);
        let mut keyword_parts = Timed::settled(keywords);
        let mut current_atk = atk;
        let mut current_keywords = keywords;
        for &(seat, timed_atk, timed_keywords) in timed {
            atk_parts.grant(seat, timed_atk, 0);
            keyword_parts.grant(seat, timed_keywords, Keywords::NONE);
            current_atk += timed_atk;
            current_keywords = current_keywords | timed_keywords;
        }
        Unit {
            id: test_id(100),
            card: CardId::new(4),
            kind: CardKind::Follower,
            atk: current_atk,
            life: 4,
            max_life: 4,
            keywords: current_keywords,
            atk_parts,
            keyword_parts,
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
            granted: Vec::new(),
            held: Held::ALL,
            hand_granted: 0,
            fused_public: false,
            copy_source: cardsim_core::InstanceId::NONE,
            board_loss: cardsim_core::BoardLoss::None,
            tribes: cardsim_core::Tribes::NONE,
            seq_step: 0,
        }
    };
    let w = cardsim_eumenides::Weights::default();
    let score = |u: Unit| {
        let mut g = game.clone();
        g.players[Seat::First.index()].board = vec![u];
        cardsim_eumenides::evaluate(&g, &db, Seat::First, &w)
    };
    let base = score(unit(3, Keywords::NONE, &[]));
    // どちらの席の期限つきの強化も評価には反映されない。
    let until_own_turn_end = score(unit(3, Keywords::NONE, &[(Seat::First, 2, Keywords::WARD)]));
    let until_opponent_turn_end = score(unit(
        3,
        Keywords::NONE,
        &[(Seat::Second, 2, Keywords::WARD)],
    ));
    assert!((base - until_own_turn_end).abs() < 1e-6);
    assert!((base - until_opponent_turn_end).abs() < 1e-6);
    // 期限なしの強化も永続の攻撃力の指定も評価を上げる。
    let permanent = score(unit(5, Keywords::WARD, &[]));
    assert!(permanent > base);
    let mut set_unit = unit(3, Keywords::NONE, &[(Seat::First, 2, Keywords::WARD)]);
    set_unit.atk_parts.set(0, 5);
    set_unit.atk = 5;
    assert!(score(set_unit) > base);
}

/// 盤面に置くユニット。評価が読む値だけを指定する。
fn board_unit(
    id: InstanceId,
    card: CardId,
    kind: CardKind,
    atk: i32,
    life: i32,
    destroyed: bool,
) -> Unit {
    Unit {
        id,
        card,
        kind,
        atk,
        life,
        max_life: life.max(0),
        keywords: Keywords::NONE,
        atk_parts: Timed::settled(atk),
        keyword_parts: Timed::settled(Keywords::NONE),
        evolution: Evolution::None,
        entered_turn: 1,
        destroyed,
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
        board_loss: cardsim_core::BoardLoss::None,
        tribes: cardsim_core::Tribes::NONE,
    }
}

// 破壊の印が付いていなくても体力0のフォロワーは死んでいる。評価は死んだフォロワーを場の強さに数えず、破壊されたアミュレットも数えない。
#[test]
fn test_evaluate_ignores_dead_units_on_either_board() {
    let db = test_db();
    let deck = make_deck(10);
    let game = Game::new(&db, [deck.clone(), deck], 1).unwrap();
    let w = cardsim_eumenides::Weights::default();
    let score = |g: &Game| cardsim_eumenides::evaluate(g, &db, Seat::First, &w);
    let base = score(&game);

    let mut my_dead = game.clone();
    my_dead.players[Seat::First.index()].board.push(board_unit(
        test_id(100),
        CardId::new(4),
        CardKind::Follower,
        4,
        0,
        false,
    ));
    assert!((score(&my_dead) - base).abs() < 1e-6);

    let mut op_dead = game.clone();
    op_dead.players[Seat::Second.index()].board.push(board_unit(
        test_id(101),
        CardId::new(4),
        CardKind::Follower,
        4,
        0,
        false,
    ));
    assert!((score(&op_dead) - base).abs() < 1e-6);

    let mut my_dead_amulet = game.clone();
    my_dead_amulet.players[Seat::First.index()]
        .board
        .push(board_unit(
            test_id(102),
            CardId::new(7),
            CardKind::Amulet,
            0,
            0,
            true,
        ));
    assert!((score(&my_dead_amulet) - base).abs() < 1e-6);

    let mut op_dead_amulet = game.clone();
    op_dead_amulet.players[Seat::Second.index()]
        .board
        .push(board_unit(
            test_id(103),
            CardId::new(7),
            CardKind::Amulet,
            0,
            0,
            true,
        ));
    assert!((score(&op_dead_amulet) - base).abs() < 1e-6);

    let mut live = game.clone();
    live.players[Seat::Second.index()].board.push(board_unit(
        test_id(104),
        CardId::new(4),
        CardKind::Follower,
        4,
        4,
        false,
    ));
    assert!(score(&live) < base, "a live follower must change the score");

    let mut my_amulet = game.clone();
    my_amulet.players[Seat::First.index()]
        .board
        .push(board_unit(
            test_id(105),
            CardId::new(7),
            CardKind::Amulet,
            0,
            0,
            false,
        ));
    assert!(score(&my_amulet) > base);

    let mut op_amulet = game.clone();
    op_amulet.players[Seat::Second.index()]
        .board
        .push(board_unit(
            test_id(106),
            CardId::new(7),
            CardKind::Amulet,
            0,
            0,
            false,
        ));
    assert!(score(&op_amulet) < base);
}

// 死んだフォロワーの攻撃力を致死の判定に含めない。
#[test]
fn test_evaluate_does_not_count_dead_followers_for_lethal_threat() {
    let db = test_db();
    let deck = make_deck(10);
    let mut game = Game::new(&db, [deck.clone(), deck], 1).unwrap();
    game.players[Seat::First.index()].life = 3;
    let w = cardsim_eumenides::Weights::default();
    let score = |g: &Game| cardsim_eumenides::evaluate(g, &db, Seat::First, &w);
    let base = score(&game);

    let mut with_dead = game.clone();
    with_dead.players[Seat::Second.index()]
        .board
        .push(board_unit(
            test_id(107),
            CardId::new(3),
            CardKind::Follower,
            3,
            0,
            false,
        ));
    assert!((score(&with_dead) - base).abs() < 1e-6);
}
