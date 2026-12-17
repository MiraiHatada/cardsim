use std::sync::Arc;

use cardsim_core::{
    Ability, Action, CardDb, CardDef, CardId, CardKind, ChoiceFilter, Class, Effect, Game,
    InstanceId, Keywords, Phase, ReserveCard, Seat, Trigger, effect::Target as EffectTarget,
};
use cardsim_encode::{ENCODING_VERSION, Encoder};
use cardsim_eumenides::{
    Agent, DeckPair, Leaf, MctsAgent, MctsConfig, NetLeaf, SelfPlayOptions, SelfPlayPhases,
    SelfPlayPolicy, SelfPlayRun, VALUE_NET_FORMAT_VERSION, VALUE_NET_MAGIC, ValueNet,
    selfplay_values, selfplay_values_with_options,
};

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
        atk: 1,
        life: 1,
        keywords: Keywords::NONE,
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
    db
}

fn push_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_f32(buf: &mut Vec<u8>, v: f32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

/// 既知の重みを持つ2層の小さなネットワークのバイト列（`in_dim -> 2 -> 1`）を作る。
fn build_tiny_net_bytes(
    float_len: usize,
    card_slots: usize,
    file_vocab: &[u32],
    embed_dim: usize,
    embedding: &[f32],
    w1: &[f32],
    b1: &[f32; 2],
    w2: &[f32; 2],
    b2: f32,
) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(VALUE_NET_MAGIC);
    push_u32(&mut bytes, VALUE_NET_FORMAT_VERSION);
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

    // 2層：(in_dim -> 2) のReLU、次に (2 -> 1) の tanh
    push_u32(&mut bytes, 2);

    let in_dim = float_len + card_slots * embed_dim;
    push_u32(&mut bytes, in_dim as u32);
    push_u32(&mut bytes, 2);
    assert_eq!(w1.len(), 2 * in_dim);
    for &x in w1 {
        push_f32(&mut bytes, x);
    }
    for &x in b1 {
        push_f32(&mut bytes, x);
    }

    push_u32(&mut bytes, 2);
    push_u32(&mut bytes, 1);
    for &x in w2 {
        push_f32(&mut bytes, x);
    }
    push_f32(&mut bytes, b2);

    bytes
}

#[test]
fn test_value_net_hand_computed_forward_and_vocab_remap() {
    let db = test_db();
    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let float_len = spec.float_len;
    let card_slots = spec.card_slots;
    let embed_dim = 2usize;
    let in_dim = float_len + card_slots * embed_dim;

    // ファイルの語彙は `k = 0`（1行目）が `CardId(10)`、`k = 1`（2行目）が `CardId(999)`。
    // `db` の CardId(20) はファイルの語彙に無いので、埋め込みは [0.0, 0.0] になる。
    let file_vocab = [10u32, 999u32];
    let embedding: [f32; 6] = [
        0.1, -0.2, // 行0：カードの無い枠
        1.5, -0.5, // 行1：CardId(10)
        9.0, 9.0, // 行2：CardId(999)（db では使わない）
    ];

    // 第1層は2つのニューロン。
    // ニューロン0は float[0]（ターン = ターン / 30.0）に重み3.0、枠10の埋め込み（my_hand_0。`float_len + 10 * 2` から始まる）に重み [2.0, 1.0] を掛ける。
    // 枠11の埋め込み（my_hand_1。`float_len + 11 * 2` から始まる）にも重み [4.0, 5.0] を掛ける。
    // ニューロン1はバイアスが負なので、入力が無ければReLUで0.0になる。
    let mut w1 = vec![0.0f32; 2 * in_dim];
    // ニューロン0の重み（`w1` の行0）：
    w1[0] = 3.0; // float[0] = turn / 30.0
    let hand0_emb_offset = float_len + 10 * embed_dim;
    let hand1_emb_offset = float_len + 11 * embed_dim;
    w1[hand0_emb_offset] = 2.0;
    w1[hand0_emb_offset + 1] = 1.0;
    w1[hand1_emb_offset] = 4.0;
    w1[hand1_emb_offset + 1] = 5.0;

    // ニューロン1の重み（`w1` の行1）：
    w1[in_dim + hand0_emb_offset] = -1.0;
    let b1 = [0.25f32, -0.5f32];

    // 第2層（2 -> 1）：
    let w2 = [0.5f32, 2.0f32];
    let b2 = -0.1f32;

    let bytes = build_tiny_net_bytes(
        float_len,
        card_slots,
        &file_vocab,
        embed_dim,
        &embedding,
        &w1,
        &b1,
        &w2,
        b2,
    );

    let net = ValueNet::from_bytes(&bytes, &enc).expect("load ValueNet from bytes");

    let deck = vec![CardId::new(10); 10];
    let mut game = Game::new(&db, [deck.clone(), deck], 1).unwrap();
    game.phase = Phase::Main(Seat::First);
    game.turn = 6; // float[0] = 6.0 / 30.0 = 0.2
    // 手札の枠0に CardId(10)（ファイルに在るので埋め込みは [1.5, -0.5]）、枠1に CardId(20)（ファイルに無いので埋め込みは [0.0, 0.0]）を置く。
    game.players[Seat::First.index()].hand = vec![
        ReserveCard::new(test_id(100), CardId::new(10)),
        ReserveCard::new(test_id(101), CardId::new(20)),
    ];

    // 手で計算すると：
    // float[0] = 6 / 30 = 0.2
    // hand_0（枠10）は CardId(10) -> 埋め込み = [1.5, -0.5]
    // hand_1（枠11）は CardId(20) -> ファイルに無い -> 埋め込み = [0.0, 0.0]
    // ニューロン0のReLUの前 = b1[0] + 3.0 * 0.2 + 2.0 * 1.5 + 1.0 * (-0.5) + 4.0 * 0.0 + 5.0 * 0.0
    //                      = 0.25 + 0.6 + 3.0 - 0.5 = 3.35
    // ニューロン0のReLUの後 = 3.35
    // ニューロン1のReLUの前 = b1[1] + (-1.0) * 1.5 = -0.5 - 1.5 = -2.0
    // ニューロン1のReLUの後 = 0.0
    // tanh の前 = b2 + 0.5 * 3.35 + 2.0 * 0.0 = -0.1 + 1.675 = 1.575
    // 出力 = tanh(1.575)
    let expected = 1.575f32.tanh();
    let actual = net.eval(&db, &enc, &game, Seat::First);
    assert!(
        (actual - expected).abs() < 1e-6,
        "expected {expected}, got {actual}"
    );

    // `Leaf::Net` のMCTSも、`horizon_turns` が0と2の両方で確かめる。
    let leaf = Arc::new(NetLeaf::new(net, enc));
    for horizon_turns in [0, 2] {
        let cfg = MctsConfig {
            candidates: 2,
            iterations: 16,
            horizon_turns,
            leaf: Leaf::Net(Arc::clone(&leaf)),
            ..MctsConfig::default()
        };
        let mut agent = MctsAgent::new(42, cfg);
        let action = agent.act(&db, &game);
        assert!(game.legal_actions(&db).contains(&action));
    }
}

#[test]
fn test_selfplay_values_deterministic_across_threads() {
    let db = test_db();
    let enc = Encoder::new(&db);
    let deck_a: Vec<CardId> = (0..20)
        .map(|i| {
            if i % 2 == 0 {
                CardId::new(10)
            } else {
                CardId::new(20)
            }
        })
        .collect();
    let deck_b = deck_a.clone();

    for (both_views, phases) in [(false, SelfPlayPhases::Main), (true, SelfPlayPhases::All)] {
        let decks = DeckPair {
            a: &deck_a,
            b: &deck_b,
        };
        let d1 = selfplay_values(
            &db,
            &enc,
            decks,
            SelfPlayRun {
                games: 12,
                seed: 12345,
                threads: 1,
            },
            0.15,
            4,
            both_views,
            phases,
        );
        let d4 = selfplay_values(
            &db,
            &enc,
            decks,
            SelfPlayRun {
                games: 12,
                seed: 12345,
                threads: 4,
            },
            0.15,
            4,
            both_views,
            phases,
        );

        let max_per_game = if both_views { 8 } else { 4 };
        assert!(d1.samples > 0 && d1.samples <= 12 * max_per_game);
        assert_eq!(d1.samples, d4.samples);
        assert_eq!(d1.floats, d4.floats);
        assert_eq!(d1.cards, d4.cards);
        assert_eq!(d1.values, d4.values);
        for &v in &d1.values {
            assert!(v == -1.0 || v == 0.0 || v == 1.0);
        }
    }
    let _ = Action::EndTurn;
}

#[test]
fn test_selfplay_values_both_views_pair_labels_are_negatives() {
    let mut db = test_db();
    // 対象を選ぶファンファーレを持つフォロワーを足し、対局中に `Choosing` フェーズが起きるようにする。
    db.insert(CardDef {
        id: CardId::new(30),
        name: "c30".to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 2,
        atk: 2,
        life: 2,
        abilities: vec![
            Ability::new(
                Trigger::Fanfare,
                Effect::Damage(EffectTarget::Chosen(0), 1.into()),
            )
            .choose(ChoiceFilter::EnemyFollower, 1),
        ],
        ..Default::default()
    });
    let enc = Encoder::new(&db);
    let deck_a: Vec<CardId> = (0..20)
        .map(|i| match i % 3 {
            0 => CardId::new(10),
            1 => CardId::new(20),
            _ => CardId::new(30),
        })
        .collect();
    let deck_b = deck_a.clone();

    let data = selfplay_values(
        &db,
        &enc,
        DeckPair {
            a: &deck_a,
            b: &deck_b,
        },
        SelfPlayRun {
            games: 16,
            seed: 777,
            threads: 2,
        },
        0.1,
        6,
        true,
        SelfPlayPhases::All,
    );

    assert!(data.samples > 0);
    assert_eq!(data.samples % 2, 0, "both_views must produce state pairs");

    let mut non_draw_pairs = 0usize;
    for &[v0, v1] in data.values.as_chunks::<2>().0 {
        if v0 != 0.0 || v1 != 0.0 {
            assert!(
                (v0 == 1.0 && v1 == -1.0) || (v0 == -1.0 && v1 == 1.0),
                "expected opposite +/-1 labels for state pair, got ({v0}, {v1})"
            );
            assert_eq!(v0, -v1);
            non_draw_pairs += 1;
        }
    }
    assert!(
        non_draw_pairs > 0,
        "expected at least one non-draw state pair"
    );

    // `Mcts` の方策でも、スレッド数によらず同じで、正しい対になることを確かめる。
    let opts_1 = SelfPlayOptions {
        games: 4,
        seed: 55,
        epsilon: 0.1,
        samples_per_game: 3,
        threads: 1,
        both_views: true,
        phases: SelfPlayPhases::All,
        policy: SelfPlayPolicy::Mcts(MctsConfig {
            candidates: 2,
            iterations: 8,
            horizon_turns: 1,
            ..MctsConfig::default()
        }),
    };
    let opts_2 = SelfPlayOptions {
        threads: 2,
        ..opts_1.clone()
    };
    let m1 = selfplay_values_with_options(&db, &enc, &deck_a, &deck_b, &opts_1);
    let m2 = selfplay_values_with_options(&db, &enc, &deck_a, &deck_b, &opts_2);
    assert_eq!(m1.samples, m2.samples);
    assert_eq!(m1.floats, m2.floats);
    assert_eq!(m1.cards, m2.cards);
    assert_eq!(m1.values, m2.values);
}
