use std::sync::Arc;

use cardsim_belief::PlayerKnowledge;
use cardsim_core::Timed;
use cardsim_core::{
    ACTION_SPACE, Ability, Action, CardDb, CardDef, CardId, CardKind, ChoiceFilter, Class, Effect,
    Evolution, Game, Held, InstanceId, Keywords, Phase, ReserveCard, Seat, Target, Trigger, Unit,
    effect::Target as EffectTarget,
};
use cardsim_encode::{ENCODING_VERSION, Encoder};
use cardsim_eumenides::{
    AZ_NET_FORMAT_VERSION, AZ_NET_MAGIC, Agent, AzAgent, AzConfig, AzNet, AzSearch, DeckBelief,
    DeckPair, PolicyValueNet, SelfPlayRun, TempSchedule, eval_az_matchup, play_game, selfplay_az,
};

// 知識のテストと同じ小さなカードと盤面。
#[path = "../../belief/tests/common/mod.rs"]
mod common;

/// テストが手で書くIDの下限。
const TEST_ID_BASE: u32 = 1 << 31;

/// テストの番号 `n` の個体ID。`Game::alloc_id` が1回の対局の中で振るIDは `1 << 31` に届かないので、エンジンのIDと重ならない。
fn test_id(n: u32) -> InstanceId {
    InstanceId(TEST_ID_BASE + n)
}

fn test_db() -> CardDb {
    let mut db = CardDb::new();
    db.insert(CardDef {
        id: CardId::new(10),
        name: "c10".to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 1,
        atk: 2,
        life: 1,
        keywords: Keywords::STORM,
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(20),
        name: "c20".to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 2,
        atk: 2,
        life: 2,
        keywords: Keywords::WARD,
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(30),
        name: "c30".to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 4,
        atk: 3,
        life: 3,
        abilities: vec![
            Ability::new(
                Trigger::Fanfare,
                Effect::Damage(EffectTarget::Chosen(0), 2.into()),
            )
            .choose(ChoiceFilter::EnemyFollower, 1),
        ],
        ..Default::default()
    });
    db
}

fn push_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_f32(buf: &mut Vec<u8>, v: f32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

/// テスト用のCSAZ形式のバイト列。ReLUを使う共有層から価値ヘッドと方策ヘッドへ分岐する。
/// 各層の入出力次元は `in_dim -> 2`、`2 -> 1`、`2 -> ACTION_SPACE`。
fn build_tiny_az_bytes(
    float_len: usize,
    card_slots: usize,
    file_vocab: &[u32],
    embed_dim: usize,
    embedding: &[f32],
    w_trunk: &[f32],
    b_trunk: &[f32; 2],
    w_val: &[f32; 2],
    b_val: f32,
    w_pol: &[f32],
    b_pol: &[f32; ACTION_SPACE],
) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(AZ_NET_MAGIC);
    push_u32(&mut bytes, AZ_NET_FORMAT_VERSION);
    push_u32(&mut bytes, ENCODING_VERSION);
    push_u32(&mut bytes, float_len as u32);
    push_u32(&mut bytes, card_slots as u32);

    push_u32(&mut bytes, file_vocab.len() as u32);
    for &cid in file_vocab {
        push_u32(&mut bytes, cid);
    }

    push_u32(&mut bytes, embed_dim as u32);
    assert_eq!(embedding.len(), (file_vocab.len() + 1) * embed_dim);
    for &x in embedding {
        push_f32(&mut bytes, x);
    }

    // 共有層 (trunk)：in_dim -> 2、1層。
    push_u32(&mut bytes, 1);
    let in_dim = float_len + card_slots * embed_dim;
    push_u32(&mut bytes, in_dim as u32);
    push_u32(&mut bytes, 2);
    assert_eq!(w_trunk.len(), 2 * in_dim);
    for &x in w_trunk {
        push_f32(&mut bytes, x);
    }
    for &x in b_trunk {
        push_f32(&mut bytes, x);
    }

    // 価値ヘッド (value head)：2 -> 1。
    push_u32(&mut bytes, 2);
    push_u32(&mut bytes, 1);
    for &x in w_val {
        push_f32(&mut bytes, x);
    }
    push_f32(&mut bytes, b_val);

    // 方策ヘッド (policy head)：2 -> ACTION_SPACE。
    push_u32(&mut bytes, 2);
    push_u32(&mut bytes, ACTION_SPACE as u32);
    assert_eq!(w_pol.len(), ACTION_SPACE * 2);
    for &x in w_pol {
        push_f32(&mut bytes, x);
    }
    for &x in b_pol {
        push_f32(&mut bytes, x);
    }

    bytes
}

fn make_test_az_net(db: &CardDb) -> Arc<AzNet> {
    let enc = Encoder::new(db);
    let spec = enc.spec();
    let float_len = spec.float_len;
    let card_slots = spec.card_slots;
    let embed_dim = 2usize;
    let in_dim = float_len + card_slots * embed_dim;

    let file_vocab = [10u32, 999u32];
    let embedding: [f32; 6] = [
        0.1, -0.2, // 行0：カードの無い枠
        1.5, -0.5, // 行1：CardId(10)
        9.0, 9.0, // 行2：CardId(999)
    ];

    let mut w_trunk = vec![0.0f32; 2 * in_dim];
    w_trunk[0] = 3.0; // float[0] はターン / 30.0
    let hand0_emb_offset = float_len + 10 * embed_dim;
    let hand1_emb_offset = float_len + 11 * embed_dim;
    w_trunk[hand0_emb_offset] = 2.0;
    w_trunk[hand0_emb_offset + 1] = 1.0;
    w_trunk[hand1_emb_offset] = 4.0;
    w_trunk[hand1_emb_offset + 1] = 5.0;
    w_trunk[in_dim + hand0_emb_offset] = -1.0;
    let b_trunk = [0.25f32, -0.5f32];

    let w_val = [0.5f32, 2.0f32];
    let b_val = -0.1f32;

    let mut w_pol = vec![0.0f32; ACTION_SPACE * 2];
    let mut b_pol = [0.0f32; ACTION_SPACE];
    for a in 0..ACTION_SPACE {
        // 行動の添え字がaのとき、重みは `[0.002 * a, -0.004 * a]`、バイアスは `0.001 * a - 0.1`。
        w_pol[a * 2] = 0.002 * (a as f32);
        w_pol[a * 2 + 1] = -0.004 * (a as f32);
        b_pol[a] = 0.001 * (a as f32) - 0.1;
    }

    let bytes = build_tiny_az_bytes(
        float_len,
        card_slots,
        &file_vocab,
        embed_dim,
        &embedding,
        &w_trunk,
        &b_trunk,
        &w_val,
        b_val,
        &w_pol,
        &b_pol,
    );
    let net = PolicyValueNet::from_bytes(&bytes, &enc).expect("parse tiny CSAZ");
    Arc::new(AzNet::new(net, enc))
}

#[test]
fn test_az_net_hand_computed_forward_and_vocab_remap() {
    let db = test_db();
    let az_net = make_test_az_net(&db);

    let tmp_path =
        std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("cardsim_test_tiny_az_net.bin");
    // マジックの違うバイト列は読めないことも確かめる。
    let mut bad_bytes = b"CSVN".to_vec();
    bad_bytes.extend_from_slice(&[0u8; 32]);
    assert!(PolicyValueNet::from_bytes(&bad_bytes, &az_net.encoder).is_err());

    let deck = vec![CardId::new(10); 10];
    let mut game = Game::new(&db, [deck.clone(), deck], 1).unwrap();
    game.phase = Phase::Main(Seat::First);
    game.turn = 6; // float[0] = 6.0 / 30.0 = 0.2
    game.players[Seat::First.index()].hand = vec![
        ReserveCard::new(test_id(100), CardId::new(10)),
        ReserveCard::new(test_id(101), CardId::new(20)),
    ];

    // 隠れ層の値 = [3.35, 0.0]（共有層の計算は `ValueNet` のテストと同じ）。
    // 値 = tanh(-0.1 + 0.5 * 3.35) = tanh(1.575)
    // ロジット[a] = (0.001 * a - 0.1) + (0.002 * a) * 3.35 + (-0.004 * a) * 0.0
    //             = -0.1 + 0.0077 * a
    let expected_val = 1.575f32.tanh();
    let (actual_val, actual_logits) = az_net.eval(&db, &game, Seat::First);
    assert!(
        (actual_val - expected_val).abs() < 1e-6,
        "expected value {expected_val}, got {actual_val}"
    );
    for (a, &logit) in actual_logits.iter().enumerate() {
        let expected_logit = -0.1 + 0.0077 * (a as f32);
        assert!(
            (logit - expected_logit).abs() < 1e-5,
            "logit[{a}] mismatch: expected {expected_logit}, got {logit}"
        );
    }
    let _ = tmp_path;
}

#[test]
fn test_az_agent_mulligan_lethal_and_determinism() {
    let db = test_db();
    let az_net = make_test_az_net(&db);
    let deck: Vec<CardId> = (0..15)
        .map(|i| match i % 3 {
            0 => CardId::new(10),
            1 => CardId::new(20),
            _ => CardId::new(30),
        })
        .collect();

    let mut game = Game::new(&db, [deck.clone(), deck.clone()], 5).unwrap();
    let p = &mut game.players[Seat::First.index()];
    p.hand[0] = ReserveCard::new(p.hand[0].id, CardId::new(10)); // コスト1
    p.hand[1] = ReserveCard::new(p.hand[1].id, CardId::new(30)); // コスト4なので入れ替える
    p.hand[2] = ReserveCard::new(p.hand[2].id, CardId::new(20)); // コスト2
    p.hand[3] = ReserveCard::new(p.hand[3].id, CardId::new(30)); // コスト4なので入れ替える

    let mut cfg = AzConfig::new(Arc::clone(&az_net));
    cfg.candidates = 2;
    cfg.sims = 24;

    let mut agent0 = AzAgent::new(100, cfg.clone());
    assert_eq!(agent0.act(&db, &game), Action::Mulligan { swap: 0b1010 });

    // `Phase::Main` で致命の攻撃を選ぶことを確かめる。
    let mut lethal_game = Game::new(&db, [deck.clone(), deck], 1).unwrap();
    lethal_game.phase = Phase::Main(Seat::First);
    lethal_game.turn = 2;
    lethal_game.players[Seat::Second.index()].life = 3;
    lethal_game.players[Seat::First.index()].max_pp = 2;
    lethal_game.players[Seat::First.index()].pp = 2;
    lethal_game.players[Seat::First.index()].hand =
        vec![ReserveCard::new(test_id(90), CardId::new(20))];
    lethal_game.players[Seat::First.index()].board.push(Unit {
        id: test_id(100),
        card: CardId::new(30),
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
    lethal_game.players[Seat::Second.index()].board.push(Unit {
        id: test_id(200),
        card: CardId::new(20),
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
    lethal_game.detach_with_seed(1);
    lethal_game.seal_setup(&db).unwrap();

    let lethal = Action::Attack {
        attacker: 0,
        target: Target::Leader,
    };
    let mut agent1 = AzAgent::new(42, cfg.clone());
    let mut agent2 = AzAgent::new(42, cfg);
    let (chosen1, pi1) = agent1.search_and_act(&db, &lethal_game);
    let (chosen2, pi2) = agent2.search_and_act(&db, &lethal_game);
    assert_eq!(chosen1, chosen2);
    assert_eq!(pi1, pi2);
    assert_eq!(
        chosen1, lethal,
        "AzAgent should pick exact +1 lethal attack"
    );
}

#[test]
fn test_selfplay_az_determinism_and_invariants() {
    let db = test_db();
    let az_net = make_test_az_net(&db);
    let deck_a: Vec<CardId> = (0..20)
        .map(|i| match i % 3 {
            0 => CardId::new(10),
            1 => CardId::new(20),
            _ => CardId::new(30),
        })
        .collect();
    let deck_b = deck_a.clone();

    let decks = DeckPair {
        a: &deck_a,
        b: &deck_b,
    };
    let search = AzSearch {
        candidates: 2,
        sims: 8,
    };
    let d1 = selfplay_az(
        &db,
        &az_net,
        decks,
        SelfPlayRun {
            games: 6,
            seed: 999,
            threads: 1,
        },
        search,
    );
    let d4 = selfplay_az(
        &db,
        &az_net,
        decks,
        SelfPlayRun {
            games: 6,
            seed: 999,
            threads: 4,
        },
        search,
    );

    assert!(d1.samples > 0);
    assert_eq!(d1.samples, d4.samples);
    assert_eq!(d1.floats, d4.floats);
    assert_eq!(d1.cards, d4.cards);
    assert_eq!(d1.masks, d4.masks);
    assert_eq!(d1.pis, d4.pis);
    assert_eq!(d1.values, d4.values);

    for s in 0..d1.samples {
        let mask_row = &d1.masks[s * ACTION_SPACE..(s + 1) * ACTION_SPACE];
        let pi_row = &d1.pis[s * ACTION_SPACE..(s + 1) * ACTION_SPACE];
        let mut pi_sum = 0.0f32;
        for a in 0..ACTION_SPACE {
            if !mask_row[a] {
                assert_eq!(pi_row[a], 0.0, "illegal action {a} must have pi = 0");
            } else {
                assert!(pi_row[a] >= 0.0);
                pi_sum += pi_row[a];
            }
        }
        assert!(
            (pi_sum - 1.0).abs() < 1e-4,
            "sample {s}: pi over legal actions must sum to 1.0, got {pi_sum}"
        );
        let z = d1.values[s];
        assert!(z == -1.0 || z == 0.0 || z == 1.0);
    }

    // `eval_az_matchup` も最後まで走ることを確かめる。
    let result = eval_az_matchup(
        &db,
        decks,
        &az_net,
        &az_net,
        SelfPlayRun {
            games: 4,
            seed: 123,
            threads: 2,
        },
        AzSearch {
            candidates: 1,
            sims: 4,
        },
    );
    assert_eq!(result.wins_new + result.wins_prev + result.draws, 4);
    let _ = (TempSchedule::selfplay(), play_game);
}

// 秘密だけが違う対局で、同じ seed の `AzAgent` が同じ手と同じ `pi` を返す。
// 違えるのは、相手の手札の隠れた状態（知識に入らない）。数値化もそれを出さないので、ネットは2つの盤面を見分けない。
#[test]
fn test_az_choice_does_not_depend_on_the_opponent_hidden_state() {
    let db = common::db();
    let net = make_test_az_net(&db);
    let build = || {
        common::world(
            &db,
            &[1, 2, 3],
            &[1; 6],
            &[common::FAT, common::HEAVY, 1, 1],
            &[1, 1, 1, 1],
            1,
        )
    };
    let a = build();
    let mut b = build();
    let hand = &mut b.players[Seat::Second.index()].hand;
    hand[0].state_mut().spellboosts = 2;
    hand[1].state_mut().evolutions_seen = 3;
    assert_ne!(
        a.player(Seat::Second).hand[0].state(),
        b.player(Seat::Second).hand[0].state(),
        "the hidden state differs"
    );

    // 数値化は相手の手札の隠れた状態を出さないので、ネットは2つの盤面を見分けない。
    let (value_a, logits_a) = net.eval(&db, &a, Seat::First);
    let (value_b, logits_b) = net.eval(&db, &b, Seat::First);
    assert_eq!(value_a, value_b);
    assert_eq!(logits_a, logits_b);
    assert_eq!(
        PlayerKnowledge::observe(&a, Seat::First).expect("knowledge"),
        PlayerKnowledge::observe(&b, Seat::First).expect("knowledge"),
        "the observer cannot tell the boards apart"
    );
    assert!(a.legal_actions(&db).len() > 2);

    for noise in [false, true] {
        let mut cfg = AzConfig::new(Arc::clone(&net));
        cfg.candidates = 3;
        cfg.sims = 30;
        cfg.dirichlet_noise = noise;
        for seed in [1u64, 2, 3] {
            let mut agent_a = AzAgent::new(seed, cfg.clone());
            let mut agent_b = AzAgent::new(seed, cfg.clone());
            let (action_a, pi_a) = agent_a.search_and_act(&db, &a);
            let (action_b, pi_b) = agent_b.search_and_act(&db, &b);
            assert_eq!(
                action_a, action_b,
                "noise {noise} seed {seed}: the chosen actions differ"
            );
            assert_eq!(pi_a, pi_b, "noise {noise} seed {seed}: pi differs");
        }
    }
}

/// どの種でも候補が作れない事前分布。
struct NoPrior;

impl cardsim_belief::DeckPrior for NoPrior {
    fn sample(
        &self,
        _: &cardsim_belief::CardCounts,
        _: &mut cardsim_core::Rng,
    ) -> Option<Vec<CardId>> {
        None
    }
}

// 候補が作れなければ合法手から一様に選び、方策分布は返さない。合法手が1つしかない場合とマリガンは `blind_moves` に数えない。
#[test]
fn test_az_without_candidates_returns_no_distribution() {
    let db = common::db();
    let mut cfg = AzConfig::new(make_test_az_net(&db));
    cfg.candidates = 3;
    cfg.sims = 6;
    cfg.deck_belief = DeckBelief::Prior(Arc::new(NoPrior));

    let game = common::world(
        &db,
        &[1, 2, 3],
        &[1; 6],
        &[common::FAT, common::HEAVY],
        &[1, 1, 1, 1],
        1,
    );
    let legal = game.legal_actions(&db);
    assert!(legal.len() > 2);
    let mut agent = AzAgent::new(1, cfg.clone());
    let (action, pi) = agent.search_and_act(&db, &game);
    assert!(legal.contains(&action));
    assert_eq!(pi, None);
    assert_eq!(agent.blind_moves(), 1);
    agent.reset_game();
    assert_eq!(agent.blind_moves(), 0);

    // 4コストだけのデッキでは、先攻の1ターン目はターン終了しかできない。
    let deck = vec![CardId::new(common::HEAVY); 20];
    let mut game = Game::new(&db, [deck.clone(), deck], 1).expect("valid decks");
    let (mulligan, pi) = agent.search_and_act(&db, &game);
    assert!(matches!(mulligan, Action::Mulligan { .. }));
    assert!(pi.is_some());
    for _ in 0..2 {
        game.step(&db, Action::Mulligan { swap: 0 })
            .expect("legal action");
    }
    assert_eq!(game.legal_actions(&db), [Action::EndTurn]);
    let (action, pi) = agent.search_and_act(&db, &game);
    assert_eq!(action, Action::EndTurn);
    assert!(pi.is_some());
    assert_eq!(agent.blind_moves(), 0);
}

// `AzAgent` どうしが小さな反復で終局まで打てる（候補のルートの評価でパニックしない）。
#[test]
fn test_az_agents_play_whole_games_on_candidate_roots() {
    let db = test_db();
    let az_net = make_test_az_net(&db);
    let deck: Vec<CardId> = (0..20)
        .map(|i| match i % 3 {
            0 => CardId::new(10),
            1 => CardId::new(20),
            _ => CardId::new(30),
        })
        .collect();
    let mut cfg = AzConfig::new(az_net);
    cfg.candidates = 2;
    cfg.sims = 6;
    cfg.dirichlet_noise = true;
    for seed in 1..=4u64 {
        let mut first = AzAgent::new(seed * 2, cfg.clone());
        let mut second = AzAgent::new(seed * 2 + 1, cfg.clone());
        let result = play_game(
            &db,
            [deck.clone(), deck.clone()],
            seed,
            &mut [&mut first, &mut second],
            400,
        );
        assert!(result.is_some(), "seed {seed}: the game did not finish");
    }
}
