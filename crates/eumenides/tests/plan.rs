//! ターンの計画の列挙（`cardsim_eumenides::plan`）。

use std::time::Duration;

use cardsim_core::Timed;
use cardsim_core::{
    Ability, Action, Activation, CardDb, CardDef, CardId, CardKind, ChoiceFilter, Class, Crest,
    Effect, Enactment, Evolution, Game, Held, InstanceId, Keywords, Ledger, Outcome, Pending,
    PendingDraft, Phase, Pick, ReserveCard, Rng, Seat, Slot, Target, Tribes, Trigger, Unit,
    effect::Target as EffectTarget,
};
use cardsim_eumenides::{
    LeafKind, LeafKinds, PlanConfig, PlanKey, board_key, enumerate_plans, replay,
};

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

fn make_deck(len: usize) -> Vec<CardId> {
    (0..len)
        .map(|i| CardId::new(((i % 6) + 1) as u32))
        .collect()
}

/// `Seat::First` が行動する `turn` ターンの盤面。手札と場は空、PPは3。
fn new_game(db: &CardDb, turn: u32) -> Game {
    let deck = make_deck(30);
    let mut game = Game::new(db, [deck.clone(), deck], 7).expect("valid decks");
    game.phase = Phase::Main(Seat::First);
    game.turn = turn;
    for seat in [Seat::First, Seat::Second] {
        let p = &mut game.players[seat.index()];
        p.turns_taken = turn;
        p.max_pp = 3;
        p.pp = 3;
        p.hand.clear();
        p.board.clear();
    }
    game
}

fn unit(id: u32, card: u32, atk: i32, life: i32, entered_turn: u32) -> Unit {
    Unit {
        id: test_id(id),
        card: CardId::new(card),
        kind: CardKind::Follower,
        atk,
        life,
        max_life: life,
        keywords: Keywords::NONE,
        atk_parts: Timed::settled(atk),
        keyword_parts: Timed::settled(Keywords::NONE),
        evolution: Evolution::None,
        entered_turn,
        attacks: 0,
        destroyed: false,
        countdown: None,
        sigils: 0,
        fused_kinds: 0,
        engage_used: false,
        once_used: false,
        seq_step: 0,
        options_used: 0,
        granted: Vec::new(),
        held: Held::ALL,
        hand_granted: 0,
        fused_public: false,
        copy_source: cardsim_core::InstanceId::NONE,
        board_loss: cardsim_core::BoardLoss::None,
        tribes: Tribes::NONE,
    }
}

fn hand_card(id: u32, card: u32) -> ReserveCard {
    ReserveCard::new(test_id(id), CardId::new(card))
}

fn play(hand: usize) -> Action {
    Action::Play { hand }
}

fn attack(attacker: usize, target: Target) -> Action {
    Action::Attack { attacker, target }
}

fn key_of(game: &Game, key: PlanKey) -> u64 {
    match key {
        PlanKey::StateHash => game.state_hash_with_internals(),
        PlanKey::BoardKey => board_key(game),
        PlanKey::None => unreachable!("a plan has no key without merging"),
    }
}

#[test]
fn a_small_board_has_the_leaves_a_person_counts() {
    // 自分の場に攻撃可能な2/2と3/3、相手の場に1/6を用意する。両プレイヤーの手札は空。
    // 合法手は攻撃とターン終了だけなので、行動の並びを次のように数えられる。
    // - ターン終了だけ：1通り
    // - 攻撃1回の後にターン終了：攻撃するフォロワー2体 × 攻撃対象2種類 = 4通り
    // - 攻撃2回の後にターン終了：攻撃順2通り × 最初の攻撃対象2種類 × 次の攻撃対象2種類 = 8通り
    // 合計13通り。
    //
    // 両方が攻撃してもフォロワーは破壊されない。各フォロワーの攻撃対象が同じなら、攻撃順を入れ替えても同じ盤面になるため、次の4組をマージできる。
    //   2/2→フォロワー、3/3→フォロワー  =  3/3→フォロワー、2/2→フォロワー
    //   2/2→フォロワー、3/3→リーダー    =  3/3→リーダー、2/2→フォロワー
    //   2/2→リーダー、3/3→フォロワー    =  3/3→フォロワー、2/2→リーダー
    //   2/2→リーダー、3/3→リーダー      =  3/3→リーダー、2/2→リーダー
    //
    // 相異なる盤面は13 − 4 = 9。実体番号と乱数状態も各組で一致するため、`PlanKey::StateHash` でもマージされる。
    let db = test_db();
    let mut game = new_game(&db, 3);
    game.players[Seat::First.index()].board = vec![unit(100, 2, 2, 2, 1), unit(101, 4, 3, 3, 1)];
    game.players[Seat::Second.index()].board = vec![unit(200, 3, 1, 6, 2)];

    let config = PlanConfig {
        keep_actions: true,
        ..PlanConfig::default()
    };
    for key in [PlanKey::StateHash, PlanKey::BoardKey] {
        let report = enumerate_plans(&db, &game, Seat::First, key, &config);
        assert!(!report.truncated, "{key:?} should finish on this board");
        assert_eq!(report.plans, 9, "{key:?}: distinct leaf boards");
        assert_eq!(
            report.kinds,
            LeafKinds {
                opponent_turn: 9,
                opponent_choice: 0,
                game_over: 0,
            }
        );
        // どの葉も相手のターンで、その行動の列を再生すると葉のキーになる。
        for leaf in &report.leaves {
            assert_eq!(leaf.kind, LeafKind::OpponentTurn);
            let replayed = replay(&db, &game, &leaf.actions).expect("recorded plan replays");
            assert!(matches!(replayed.phase, Phase::Main(Seat::Second)));
            assert_eq!(key_of(&replayed, key), leaf.key, "{key:?}: {leaf:?}");
        }
    }

    // マージしなければ13本すべてを数える。
    let raw = enumerate_plans(&db, &game, Seat::First, PlanKey::None, &config);
    assert_eq!(raw.plans, 13);
    assert_eq!(raw.kinds.opponent_turn, 13);

    // リーダーへの2回の攻撃は、順番が違っても1つの盤面。
    let first = [
        attack(0, Target::Leader),
        attack(1, Target::Leader),
        Action::EndTurn,
    ];
    let second = [
        attack(1, Target::Leader),
        attack(0, Target::Leader),
        Action::EndTurn,
    ];
    let a = replay(&db, &game, &first).unwrap();
    let b = replay(&db, &game, &second).unwrap();
    assert_eq!(
        board_key(&a),
        board_key(&b),
        "one board under the board key"
    );
    assert_eq!(
        a.state_hash(),
        b.state_hash(),
        "the same state is reached, so the plan key merges it too"
    );
}

#[test]
fn the_board_key_does_not_depend_on_the_deck_vector_order() {
    // 山札は順の無い集まり。`Vec` の並びだけを逆にしても、同じ盤面として同じキーになる。
    let db = test_db();
    let game = new_game(&db, 3);
    let mut reversed = game.clone();
    for seat in [Seat::First, Seat::Second] {
        let cards: Vec<ReserveCard> = reversed.players[seat.index()]
            .deck
            .iter()
            .rev()
            .cloned()
            .collect();
        reversed.players[seat.index()].deck = cards.into();
    }
    assert_eq!(
        game.state_hash(),
        reversed.state_hash(),
        "the same cards are the same board"
    );
    assert_eq!(
        board_key(&game),
        board_key(&reversed),
        "the board key does not see the deck order"
    );
}

#[test]
fn the_state_hash_key_keeps_a_different_random_state_apart() {
    // 同じ盤面でも乱数の状態が違えば、乱数の効果の出目が変わる。盤面のハッシュはそれを映さないので、転置表のキーは内部の状態も混ぜたハッシュにする。
    let db = test_db();
    let game = new_game(&db, 3);
    let mut renewed = game.clone();
    renewed.renew_random(8);
    assert_eq!(game.state_hash(), renewed.state_hash(), "the same board");
    assert_ne!(
        key_of(&game, PlanKey::StateHash),
        key_of(&renewed, PlanKey::StateHash),
        "the plan key keeps the random state"
    );

    let config = PlanConfig {
        keep_actions: false,
        ..PlanConfig::default()
    };
    let a = enumerate_plans(&db, &game, Seat::First, PlanKey::StateHash, &config);
    let b = enumerate_plans(&db, &renewed, Seat::First, PlanKey::StateHash, &config);
    assert_eq!(
        a.plans, b.plans,
        "the actions do not depend on the random state"
    );
    assert!(!a.leaves.is_empty());
    assert!(
        b.leaves
            .iter()
            .all(|other| a.leaves.iter().all(|leaf| leaf.key != other.key)),
        "no leaf merges across the random states"
    );
}

#[test]
fn order_only_plans_merge_under_both_keys_but_state_hash_keeps_the_remaining_hand() {
    // 同じ1コストのフォロワー2枚を手札に持ち、PPは2。2枚出し切る順番が違っても、場の実体番号は出した順に払い出されるので同じ盤面になる。
    // 1枚だけ出した盤面は、残る手札の実体番号が違うので `PlanKey::StateHash` では分かれ、盤面のキーではマージする。
    //
    // 列は、ターン終了 / 1枚出してターン終了（2本）/ 2枚出してターン終了（2本）で計5本。
    let db = test_db();
    let mut game = new_game(&db, 3);
    game.players[Seat::First.index()].pp = 2;
    game.players[Seat::First.index()].hand = vec![hand_card(100, 1), hand_card(101, 1)];

    let config = PlanConfig {
        keep_actions: true,
        max_probes: 8,
        ..PlanConfig::default()
    };

    let by_state = enumerate_plans(&db, &game, Seat::First, PlanKey::StateHash, &config);
    assert_eq!(
        by_state.plans, 4,
        "the two-card orders reach the same state, so the plan key merges them"
    );
    assert_eq!(by_state.merges, 1, "only the two-card orders merge");

    let by_board = enumerate_plans(&db, &game, Seat::First, PlanKey::BoardKey, &config);
    assert_eq!(by_board.plans, 3, "the board key merges the two orders");
    assert_eq!(by_board.merges, 1, "the second order's one-card board");
    assert!(!by_board.truncated);
    // `MergeProbe` に記録した両方の行動の並びを再生すると、同じ `board_key` の盤面になる。
    assert!(!by_board.probes.is_empty(), "probes were asked for");
    for probe in &by_board.probes {
        let first = replay(&db, &game, &probe.first).unwrap();
        let second = replay(&db, &game, &probe.second).unwrap();
        assert_eq!(board_key(&first), board_key(&second));
        assert_eq!(board_key(&first), probe.key);
        assert_ne!(first.state_hash(), second.state_hash());
    }

    // フォロワー2枚を出す順番の違いは、盤面のキーでは1つの盤面になる。
    let first = [play(0), play(0), Action::EndTurn];
    let second = [play(1), play(0), Action::EndTurn];
    let a = replay(&db, &game, &first).unwrap();
    let b = replay(&db, &game, &second).unwrap();
    assert_eq!(board_key(&a), board_key(&b));
    assert_eq!(
        a.state_hash(),
        b.state_hash(),
        "the instance ids are given in play order, so the states are the same"
    );

    let raw = enumerate_plans(&db, &game, Seat::First, PlanKey::None, &config);
    assert_eq!(raw.plans, 5);
}

#[test]
fn recorded_plans_replay_to_their_key_on_random_boards() {
    let db = test_db();
    let mut rng = Rng::new(20_261_022);
    let mut checked = 0usize;
    let config = PlanConfig {
        max_nodes: 400,
        max_time: Some(Duration::from_secs(5)),
        keep_actions: true,
        max_probes: 0,
    };
    for board in 0..24u64 {
        let game = random_board(&db, &mut rng);
        for key in [PlanKey::StateHash, PlanKey::BoardKey] {
            let report = enumerate_plans(&db, &game, Seat::First, key, &config);
            assert!(report.nodes > 0);
            for leaf in &report.leaves {
                let replayed = replay(&db, &game, &leaf.actions)
                    .unwrap_or_else(|e| panic!("board {board}: {e}"));
                assert_eq!(key_of(&replayed, key), leaf.key, "board {board}: {leaf:?}");
                match (leaf.kind, replayed.phase) {
                    (LeafKind::OpponentTurn, Phase::Main(s)) => assert_eq!(s, Seat::Second),
                    (LeafKind::OpponentChoice, Phase::Choosing(s)) => assert_eq!(s, Seat::Second),
                    (LeafKind::GameOver(outcome), Phase::Over(seen)) => assert_eq!(outcome, seen),
                    (kind, phase) => panic!("board {board}: leaf {kind:?} replayed to {phase:?}"),
                }
                checked += 1;
            }
        }
    }
    assert!(checked > 100, "only {checked} leaves were replayed");
}

#[test]
fn a_lethal_attack_is_a_game_over_leaf() {
    let db = test_db();
    let mut game = new_game(&db, 3);
    game.players[Seat::First.index()].board = vec![unit(100, 4, 4, 4, 1)];
    game.players[Seat::Second.index()].life = 4;

    let config = PlanConfig {
        keep_actions: true,
        ..PlanConfig::default()
    };
    let report = enumerate_plans(&db, &game, Seat::First, PlanKey::BoardKey, &config);
    assert_eq!(report.kinds.game_over, 1);
    assert_eq!(
        report.kinds.opponent_turn, 1,
        "ending the turn is the other plan"
    );
    let lethal = report
        .leaves
        .iter()
        .find(|leaf| leaf.kind == LeafKind::GameOver(Outcome::Win(Seat::First)))
        .expect("the lethal attack is a leaf");
    assert_eq!(lethal.actions, vec![attack(0, Target::Leader)]);
}

#[test]
fn my_own_choosing_phase_is_searched_through() {
    // 3ダメージのスペルは対象が1つなので、自分の `Phase::Choosing` も計画の一部になる。
    // 敵のフォロワー1体につき1本の分岐。
    let db = test_db();
    let mut game = new_game(&db, 3);
    game.players[Seat::First.index()].pp = 2;
    game.players[Seat::First.index()].hand = vec![hand_card(100, 6)];
    // 相異なるフォロワー2体。どちらを倒すかで盤面が変わる（同じ2体ならマージする。盤面のキーはそのため）。
    game.players[Seat::Second.index()].board = vec![unit(200, 3, 1, 3, 2), unit(201, 2, 2, 2, 2)];
    let config = PlanConfig {
        keep_actions: true,
        ..PlanConfig::default()
    };
    let report = enumerate_plans(&db, &game, Seat::First, PlanKey::BoardKey, &config);
    assert_eq!(report.kinds.opponent_choice, 0);
    let picks: Vec<&Vec<Action>> = report
        .leaves
        .iter()
        .filter(|leaf| leaf.actions.len() > 1 && leaf.actions[0] == play(0))
        .map(|leaf| &leaf.actions)
        .collect();
    assert_eq!(picks.len(), 2, "one leaf per enemy follower picked");
    assert!(
        picks
            .iter()
            .any(|actions| actions.contains(&Action::Choose(Pick::Enemy(0)))),
        "{picks:?}"
    );
    assert!(
        picks
            .iter()
            .any(|actions| actions.contains(&Action::Choose(Pick::Enemy(1)))),
        "{picks:?}"
    );
}

#[test]
fn the_node_limit_truncates_and_says_so() {
    let db = test_db();
    let mut game = new_game(&db, 3);
    game.players[Seat::First.index()].board = vec![unit(100, 2, 2, 2, 1)];
    game.players[Seat::Second.index()].board = vec![unit(200, 3, 1, 6, 2)];

    let config = PlanConfig {
        max_nodes: 0,
        max_time: None,
        ..PlanConfig::default()
    };
    let report = enumerate_plans(&db, &game, Seat::First, PlanKey::BoardKey, &config);
    assert!(report.truncated);
    assert_eq!(report.plans, 0);
    assert_eq!(report.nodes, 1, "the searched board counts as one node");
}

/// 手札・場・クレスト・処理待ちの参照をすべて持つ盤面。場の1番は0番のコピー。
fn board_with_every_reference(db: &CardDb) -> Game {
    let mut game = new_game(db, 3);
    let first = Seat::First.index();
    let second = Seat::Second.index();
    game.players[first].hand = vec![hand_card(110, 1), hand_card(111, 2)];
    game.players[first].board = vec![
        unit(100, 2, 2, 2, 1),
        unit(101, 2, 2, 2, 1),
        unit(102, 4, 3, 3, 1),
    ];
    game.players[second].hand = vec![hand_card(200, 1)];
    game.players[second].board = vec![unit(201, 3, 1, 6, 2)];
    game.players[first].leader_area.crests = vec![crest(120, 3, None)];
    game.players[second].leader_area.crests = vec![crest(220, 5, Some(2))];
    let source = game.players[first].board[0].id;
    game.players[first].board[1].copy_source = source;
    let copied_from_hand = game.players[first].hand[0].id;
    let enemy = game.players[second].board[0].id;
    let before = Ledger::capture(&game, Seat::First, Some(source));
    game.pending = Some(Pending {
        activation: Activation::Evolve {
            unit: source,
            super_evolve: false,
        },
        slots: vec![Slot {
            ability: 0,
            filter: ChoiceFilter::EnemyFollower,
            count: 2,
            picked: vec![copied_from_hand, enemy],
            picked_leader: false,
            modes: Vec::new(),
        }],
        draft: Box::new(PendingDraft::new(
            Enactment::Evolve {
                before,
                seat: Seat::First,
                unit: source,
                super_evolve: false,
                manual: true,
            },
            1,
        )),
    });
    game
}

fn crest(id: u32, card: u32, countdown: Option<u8>) -> Crest {
    Crest {
        id: test_id(id),
        card: CardId::new(card),
        countdown,
        once_used: false,
        options_used: 0,
        seq_step: 0,
    }
}

/// 手で書いた個体IDをすべて `delta` だけずらす。予約の値はそのまま。
fn shift_instance_ids(game: &mut Game, delta: u32) {
    for player in &mut game.players {
        for card in &mut player.hand {
            card.id = shifted(card.id, delta);
        }
        for unit in &mut player.board {
            unit.id = shifted(unit.id, delta);
            unit.copy_source = shifted(unit.copy_source, delta);
        }
        for crest in &mut player.leader_area.crests {
            crest.id = shifted(crest.id, delta);
        }
        for card in &mut player.deck {
            card.id = shifted(card.id, delta);
        }
    }
    if let Some(pending) = &mut game.pending {
        match &mut pending.activation {
            Activation::Play { card, .. } => card.id = shifted(card.id, delta),
            Activation::Evolve { unit, .. } | Activation::Engage { unit } => {
                *unit = shifted(*unit, delta);
            }
            Activation::Fuse { card } => *card = shifted(*card, delta),
        }
        for slot in &mut pending.slots {
            for picked in &mut slot.picked {
                *picked = shifted(*picked, delta);
            }
        }
        match &mut pending.draft.enactment {
            Enactment::Play { id, .. } => *id = shifted(*id, delta),
            Enactment::Evolve { unit, .. }
            | Enactment::Engage { unit, .. }
            | Enactment::Fuse { target: unit, .. } => *unit = shifted(*unit, delta),
            Enactment::Attack {
                attacker, target, ..
            } => {
                *attacker = shifted(*attacker, delta);
                if let cardsim_core::AttackTarget::Unit(id) = target {
                    *id = shifted(*id, delta);
                }
            }
            Enactment::ArmExtraPp { .. } | Enactment::EndTurn { .. } => {}
        }
        if let Enactment::Fuse { materials, .. } = &mut pending.draft.enactment {
            for (id, _) in materials {
                *id = shifted(*id, delta);
            }
        }
        if let Some(unit) = &mut pending.draft.enactment.before_mut().unit {
            unit.id = shifted(unit.id, delta);
        }
    }
}

fn shifted(id: InstanceId, delta: u32) -> InstanceId {
    if id == InstanceId::NONE || id == InstanceId::HAND_COPY {
        id
    } else {
        InstanceId(id.0 + delta)
    }
}

#[test]
fn the_board_key_does_not_depend_on_how_the_instance_ids_were_given() {
    let db = test_db();
    let game = board_with_every_reference(&db);
    let mut shifted_game = game.clone();
    shift_instance_ids(&mut shifted_game, 10_000);
    assert_ne!(
        game.state_hash_with_internals(),
        shifted_game.state_hash_with_internals(),
        "the internal numbers differ"
    );
    assert_eq!(
        board_key(&game),
        board_key(&shifted_game),
        "the same board under the board key"
    );
}

#[test]
fn the_board_key_rewrites_every_pending_reference() {
    let db = test_db();
    let game = board_with_every_reference(&db);
    let unit = game.players[Seat::First.index()].board[0].id;
    let hand = game.players[Seat::First.index()].hand[0].id;
    let activations = [
        Activation::Evolve {
            unit,
            super_evolve: true,
        },
        Activation::Engage { unit },
        Activation::Fuse { card: hand },
        Activation::Play {
            card: hand_card(999, 1),
            enhance: 2,
            played_as: Some(CardId::new(2)),
        },
    ];
    for activation in activations {
        let mut base = game.clone();
        base.pending.as_mut().expect("a pending").activation = activation.clone();
        let mut shifted_game = base.clone();
        shift_instance_ids(&mut shifted_game, 10_000);
        assert_eq!(board_key(&base), board_key(&shifted_game), "{activation:?}");
    }
}

#[test]
fn the_board_key_keeps_copies_from_different_units_apart() {
    let db = test_db();
    let game = board_with_every_reference(&db);
    let mut other = game.clone();
    other.players[Seat::First.index()].board[1].copy_source =
        other.players[Seat::First.index()].board[2].id;
    assert_ne!(
        board_key(&game),
        board_key(&other),
        "the copy comes from a different unit"
    );
}

#[test]
fn the_board_key_merges_copy_sources_that_left_every_zone() {
    let db = test_db();
    let game = board_with_every_reference(&db);
    let mut first = game.clone();
    first.players[Seat::First.index()].board[1].copy_source = test_id(900);
    let mut second = game.clone();
    second.players[Seat::First.index()].board[1].copy_source = test_id(901);
    assert_eq!(
        board_key(&first),
        board_key(&second),
        "a copy source that is gone is only known to be gone"
    );
    // 予約の値は、無い元とも、生きている元とも区別する。
    let mut hand_copy = first.clone();
    hand_copy.players[Seat::First.index()].board[1].copy_source = InstanceId::HAND_COPY;
    assert_ne!(board_key(&first), board_key(&hand_copy));
    assert_ne!(board_key(&game), board_key(&hand_copy));
}

/// 対局の途中の盤面。小さなテスト用のカードデータから作る。
fn random_board(db: &CardDb, rng: &mut Rng) -> Game {
    let turn = 2 + rng.below(8) as u32;
    let mut game = new_game(db, turn);
    let pp = 1 + rng.below(6) as u32;
    for seat in [Seat::First, Seat::Second] {
        let base = seat.index() as u32 * 100;
        let mut hand = Vec::new();
        for i in 0..(1 + rng.below(4)) {
            hand.push(hand_card(1000 + base + i as u32, 1 + rng.below(6) as u32));
        }
        let mut board = Vec::new();
        for i in 0..rng.below(3) {
            let entered = if rng.below(3) == 0 { turn } else { turn - 1 };
            board.push(unit(
                2000 + base + i as u32,
                1 + rng.below(4) as u32,
                1 + rng.below(5) as i32,
                1 + rng.below(5) as i32,
                entered,
            ));
        }
        let life = 10 + rng.below(10) as i32;
        let p = &mut game.players[seat.index()];
        p.hand = hand;
        p.board = board;
        p.max_pp = pp as u8;
        p.pp = pp as u8;
        p.ep = 2;
        p.sep = 2;
        p.turns_taken = turn;
        p.life = life;
    }
    game
}
