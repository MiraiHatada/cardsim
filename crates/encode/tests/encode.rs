use cardsim_core::effect::{Event, EvolveKind, FusionFilter, Target as EffectTarget};
use cardsim_core::{
    Ability, Action, Actor, CardDb, CardDef, CardFilter, CardId, CardKind, ChoiceFilter, Class,
    Cond, DeckBottom, Effect, Evolution, Faith, Gained, Game, Held, InstanceId, Keywords,
    LeaderMarks, Phase, ReserveCard, Rewrite, Rng, Seat, SigilKind, SubjectKind, Timed, Tribes,
    Trigger, Unit, Value, Watch, Zone,
};
use cardsim_encode::{CARD_FEATS, ENCODING_VERSION, Encoder, Spec, Vocab};
use std::collections::BTreeSet;

// 知識のテストと同じ小さなカードと盤面。
#[path = "../../belief/tests/common/mod.rs"]
mod belief_common;

/// テストが手で書くIDの下限。
const TEST_ID_BASE: u32 = 1 << 31;

/// テストの番号 `n` の個体ID。`Game::alloc_id` が1回の対局の中で振るIDは `1 << 31` に届かないので、エンジンのIDと重ならない。
fn test_id(n: u32) -> InstanceId {
    InstanceId(TEST_ID_BASE + n)
}

fn test_db() -> CardDb {
    let mut db = CardDb::new();
    let cards = [
        // トークン・1コスト：1コスト1/1のニュートラルフォロワー
        CardDef {
            id: CardId::new(10),
            name: "knight 1/1".to_string(),
            class: Class::Sword,
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            keywords: Keywords::NONE,
            ..Default::default()
        },
        // 2コスト2/2の【守護】フォロワー
        CardDef {
            id: CardId::new(20),
            name: "shield guardian 2/2".to_string(),
            class: Class::Neutral,
            kind: CardKind::Follower,
            cost: 2,
            atk: 2,
            life: 2,
            keywords: Keywords::WARD,
            ..Default::default()
        },
        // 対象を選ぶスペル：`Damage(Chosen(0), 3)` と `EnemyFollower` の選択1つ
        CardDef {
            id: CardId::new(30),
            name: "bolt".to_string(),
            class: Class::Rune,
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
        // 召喚・条件つきのエンハンス・強化・ドロー・回復・リーダーへのダメージ・範囲ダメージ
        CardDef {
            id: CardId::new(40),
            name: "commander".to_string(),
            class: Class::Sword,
            kind: CardKind::Follower,
            cost: 3,
            atk: 2,
            life: 3,
            keywords: Keywords::RUSH,
            rewrites: Vec::new(),
            tribes: Tribes::default(),
            countdown: None,
            faith: None,
            faith_link: None,
            has_spellboost: false,
            alt_forms: Vec::new(),
            abilities: vec![
                Ability::new(
                    Trigger::Fanfare,
                    Effect::Seq(vec![
                        Effect::Summon(CardId::new(10), 2.into()),
                        Effect::If(
                            Cond::Enhanced(6),
                            Box::new(Effect::Seq(vec![
                                Effect::Buff(EffectTarget::Summoned, 1, 2),
                                Effect::Grant(
                                    EffectTarget::Summoned,
                                    (Keywords::WARD | Keywords::BANE).into(),
                                ),
                                Effect::Draw(1.into()),
                            ])),
                        ),
                    ]),
                ),
                Ability::new(
                    Trigger::Evolve,
                    Effect::Seq(vec![
                        Effect::Damage(
                            EffectTarget::EnemyLeader,
                            Value::when(Cond::SuperEvolving, 4, 2),
                        ),
                        Effect::Damage(EffectTarget::EnemyFollowers, 1.into()),
                        Effect::Heal(EffectTarget::OwnLeader, 2.into()),
                    ]),
                ),
            ],
            enhance: vec![6],
        },
        // 手札を強化するフォロワー（`AllyHandFollower` の選択）
        CardDef {
            id: CardId::new(50),
            name: "mentor".to_string(),
            class: Class::Dragon,
            kind: CardKind::Follower,
            cost: 3,
            atk: 3,
            life: 2,
            abilities: vec![
                Ability::new(
                    Trigger::Fanfare,
                    Effect::Seq(vec![
                        Effect::Buff(EffectTarget::Chosen(0), 1, 1),
                        Effect::RaiseMaxPp(1),
                    ]),
                )
                .choose(ChoiceFilter::AllyHandFollower, 1),
            ],
            ..Default::default()
        },
        // 【ラストワード】・`AddToHand`・`EvolveTargets` のアミュレット／フォロワー
        CardDef {
            id: CardId::new(60),
            name: "auto evolver".to_string(),
            class: Class::Abyss,
            kind: CardKind::Follower,
            cost: 4,
            atk: 3,
            life: 4,
            keywords: Keywords::DRAIN,
            abilities: vec![
                Ability::new(
                    Trigger::Fanfare,
                    Effect::EvolveTargets(EffectTarget::This, EvolveKind::Evolve),
                ),
                Ability::new(
                    Trigger::last_words(),
                    Effect::AddToHand(CardId::new(10), 1.into()),
                ),
            ],
            ..Default::default()
        },
    ];
    for c in cards {
        db.insert(c);
    }
    db
}

fn make_deck(count: usize) -> Vec<CardId> {
    let ids = [
        CardId::new(10),
        CardId::new(20),
        CardId::new(30),
        CardId::new(40),
        CardId::new(50),
        CardId::new(60),
    ];
    (0..count).map(|i| ids[i % ids.len()]).collect()
}

fn test_unit(id: u32, card: u32, kind: CardKind, atk: i32, life: i32) -> Unit {
    Unit {
        id: test_id(id),
        card: CardId::new(card),
        kind,
        atk,
        life,
        max_life: life,
        keywords: Keywords::NONE,
        atk_parts: Timed::settled(atk),
        keyword_parts: Timed::settled(Keywords::NONE),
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
    }
}

/// `viewer` の席から `game` を数値化した、区画 `segment` の値。
fn segment_values(
    enc: &Encoder,
    spec: &Spec,
    db: &CardDb,
    game: &Game,
    viewer: Seat,
    segment: &str,
) -> Vec<f32> {
    let mut floats = vec![0.0f32; spec.float_len];
    let mut cards = vec![0i32; spec.card_slots];
    enc.encode_into(db, game, viewer, &mut floats, &mut cards);
    let s = spec.segments.iter().find(|s| s.name == segment).unwrap();
    floats[s.offset..s.offset + s.len].to_vec()
}

/// `viewer` の席から `game` を数値化した、区画 `segment` の欄 `name` の値。
fn segment_field(
    enc: &Encoder,
    spec: &Spec,
    db: &CardDb,
    game: &Game,
    viewer: Seat,
    segment: &str,
    name: &str,
) -> f32 {
    let values = segment_values(enc, spec, db, game, viewer, segment);
    let s = spec.segments.iter().find(|s| s.name == segment).unwrap();
    values[s.fields.iter().position(|f| f == name).unwrap()]
}

#[test]
fn test_vocab_and_spec_consistency() {
    assert_eq!(ENCODING_VERSION, 60);
    assert_eq!(CARD_FEATS, 282);

    let db = test_db();
    let vocab = Vocab::new(&db);
    assert_eq!(
        vocab.ids(),
        &[
            CardId::new(10),
            CardId::new(20),
            CardId::new(30),
            CardId::new(40),
            CardId::new(50),
            CardId::new(60)
        ]
    );
    assert_eq!(vocab.index(CardId::new(999)), 0);
    for (k, &id) in vocab.ids().iter().enumerate() {
        assert_eq!(vocab.index(id), (k + 1) as u32);
    }

    let enc = Encoder::new(&db);
    let spec = enc.spec();
    assert_eq!(spec.card_slots, 40);
    assert_eq!(spec.card_slot_names.len(), 40);
    assert_eq!(spec.card_slot_names[19], "pending_card");
    assert_eq!(spec.card_slot_names[20], "my_crest_0");
    assert_eq!(spec.card_slot_names[24], "my_crest_4");
    assert_eq!(spec.card_slot_names[25], "opp_crest_0");
    assert_eq!(spec.card_slot_names[29], "opp_crest_4");
    assert_eq!(spec.card_slot_names[30], "my_faith_0");
    assert_eq!(spec.card_slot_names[34], "my_faith_4");
    assert_eq!(spec.card_slot_names[35], "opp_faith_0");
    assert_eq!(spec.card_slot_names[39], "opp_faith_4");
    assert_eq!(spec.card_slot_names[0], "my_board_0");
    assert_eq!(spec.card_slot_names[4], "my_board_4");
    assert_eq!(spec.card_slot_names[5], "opp_board_0");
    assert_eq!(spec.card_slot_names[9], "opp_board_4");
    assert_eq!(spec.card_slot_names[10], "my_hand_0");
    assert_eq!(spec.card_slot_names[18], "my_hand_8");

    // 区間は連続し、長さの和が float_len になる。
    let mut offset = 0;
    for seg in &spec.segments {
        assert_eq!(
            seg.offset, offset,
            "segment {} has non-contiguous offset",
            seg.name
        );
        assert!(seg.len > 0, "segment {} has empty len", seg.name);
        assert!(!seg.fields.is_empty(), "segment {} has no fields", seg.name);
        assert_eq!(
            seg.len % seg.fields.len(),
            0,
            "segment {} len {} is not a multiple of fields.len() {}",
            seg.name,
            seg.len,
            seg.fields.len()
        );
        offset += seg.len;
    }
    assert_eq!(offset, spec.float_len);

    let seg_names: Vec<&str> = spec.segments.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        seg_names,
        vec![
            "global",
            "me",
            "opp",
            "actions",
            "my_board",
            "opp_board",
            "my_hand",
            "pending",
            "crests",
            "faiths"
        ]
    );

    // `Spec` の長さで確保したバッファに `encode_into` が書き込めることを確かめる。
    let deck = make_deck(30);
    let game = Game::new(&db, [deck.clone(), deck], 1).unwrap();
    let mut floats = vec![0.0f32; spec.float_len];
    let mut cards = vec![0i32; spec.card_slots];
    enc.encode_into(&db, &game, Seat::First, &mut floats, &mut cards);
}

#[test]
fn test_known_card_features() {
    let db = test_db();
    let enc = Encoder::new(&db);
    let spec = enc.spec();

    // `my_hand` の欄の末尾から `CARD_FEATS` の欄の名前を取る。
    let hand_seg = spec
        .segments
        .iter()
        .find(|s| s.name == "my_hand")
        .expect("my_hand segment");
    let card_feat_offset_in_hand = hand_seg.fields.len() - CARD_FEATS;
    let card_field_names = &hand_seg.fields[card_feat_offset_in_hand..];
    let idx_of = |name: &str| -> usize {
        card_field_names
            .iter()
            .position(|f| f == name)
            .unwrap_or_else(|| panic!("missing card feature {name}"))
    };

    // 公式語に合わせた特徴名。
    let _ = idx_of("card_kw_ambush");
    let _ = idx_of("card_watch_event_attacked");
    let _ = idx_of("card_trig_engage");
    let _ = idx_of("card_engage_cost");
    let _ = idx_of("card_necromancy");
    assert!(!card_field_names.iter().any(|f| f == "card_kw_stealth"));
    let board_seg = spec
        .segments
        .iter()
        .find(|s| s.name == "my_board")
        .expect("my_board segment");
    assert!(board_seg.fields.iter().any(|f| f == "can_engage"));
    assert!(
        board_seg
            .fields
            .iter()
            .any(|f| f == "kw_until_own_turn_end_ambush")
    );
    assert!(
        board_seg
            .fields
            .iter()
            .any(|f| f == "kw_until_opponent_turn_end_ambush")
    );
    assert!(!board_seg.fields.iter().any(|f| f == "can_act"));

    // 1) 2コスト2/2の【守護】フォロワー（`CardId(20)`）
    let f20 = enc.card_features(CardId::new(20));
    assert_eq!(f20.len(), CARD_FEATS);
    assert!((f20[idx_of("card_cost")] - 0.2).abs() < 1e-6);
    assert!((f20[idx_of("card_atk")] - 0.2).abs() < 1e-6);
    assert!((f20[idx_of("card_life")] - 0.2).abs() < 1e-6);
    assert_eq!(f20[idx_of("card_kind_follower")], 1.0);
    assert_eq!(f20[idx_of("card_kind_spell")], 0.0);
    assert_eq!(f20[idx_of("card_class_neutral")], 1.0);
    assert_eq!(f20[idx_of("card_kw_ward")], 1.0);
    assert_eq!(f20[idx_of("card_kw_storm")], 0.0);

    // 2) `Damage(Chosen(0), 3)` と `EnemyFollower` の選択1つのスペル（`CardId(30)`）
    let f30 = enc.card_features(CardId::new(30));
    assert!((f30[idx_of("card_cost")] - 0.2).abs() < 1e-6);
    assert_eq!(f30[idx_of("card_kind_spell")], 1.0);
    assert_eq!(f30[idx_of("card_class_rune")], 1.0);
    assert_eq!(f30[idx_of("card_trig_spell")], 1.0);
    assert!((f30[idx_of("card_damage_total")] - 0.3).abs() < 1e-6);
    assert_eq!(f30[idx_of("card_damage_to_enemy_leader")], 0.0);
    assert!((f30[idx_of("card_choice_count")] - 1.0 / 3.0).abs() < 1e-6);
    assert_eq!(f30[idx_of("card_choice_enemy_follower")], 1.0);
    assert_eq!(f30[idx_of("card_choose_leader")], 0.0);
    assert_eq!(f30[idx_of("card_choice_other_ally_follower")], 0.0);
    assert_eq!(f30[idx_of("card_choice_ally_hand")], 0.0);

    // 3) 複合のカード（`CardId(40)`）
    let f40 = enc.card_features(CardId::new(40));
    assert_eq!(f40[idx_of("card_trig_fanfare")], 1.0);
    assert_eq!(f40[idx_of("card_trig_evolve")], 1.0);
    // 1/1のトークン2体の召喚（各1/1で、`(1+1)*2 = 4` → 0.4）
    assert!((f40[idx_of("card_summon_count")] - 0.2).abs() < 1e-6);
    assert!((f40[idx_of("card_summon_stats")] - 0.4).abs() < 1e-6);
    // `Value::when(SuperEvolving, 4, 2)` の最大は4（0.4）。範囲ダメージ1（0.1）と合わせて0.5。
    assert!((f40[idx_of("card_damage_to_enemy_leader")] - 0.4).abs() < 1e-6);
    assert!((f40[idx_of("card_aoe_damage")] - 0.1).abs() < 1e-6);
    assert!((f40[idx_of("card_damage_total")] - 0.5).abs() < 1e-6);
    assert!((f40[idx_of("card_buff_atk_total")] - 0.1).abs() < 1e-6);
    assert!((f40[idx_of("card_buff_life_total")] - 0.2).abs() < 1e-6);
    assert!((f40[idx_of("card_grant_keyword_count")] - 0.2).abs() < 1e-6);
    assert_eq!(f40[idx_of("card_grant_rewrite_count")], 0.0);
    assert_eq!(f40[idx_of("card_grant_to_field")], 1.0);
    assert_eq!(f40[idx_of("card_grant_to_reserve")], 0.0);
    assert_eq!(f40[idx_of("card_grant_permanent")], 1.0);
    assert_eq!(f40[idx_of("card_grant_until_end_of_turn")], 0.0);
    assert!((f40[idx_of("card_heal_total")] - 0.2).abs() < 1e-6);
    assert!((f40[idx_of("card_draw_total")] - 0.1).abs() < 1e-6);
    assert_eq!(f40[idx_of("card_conditional")], 1.0);
    assert_eq!(f40[idx_of("card_has_enhance")], 1.0);
    assert!((f40[idx_of("card_max_enhance")] - 0.6).abs() < 1e-6);

    // 4) ナイトメアのカード（`CardId(60)`）。特徴名は英語版のクラス名。
    let f60 = enc.card_features(CardId::new(60));
    assert_eq!(f60[idx_of("card_class_abyss")], 1.0);
    assert!(!card_field_names.iter().any(|f| f == "card_class_nightmare"));
}

// 相手のリーダーを指定する付与だけを `card_enemy_leader_damage_up` に数える。
#[test]
fn test_enemy_leader_damage_up_counts_only_enemy_leader_grants() {
    const ENEMY_UP: u32 = 110;
    const OWN_UP: u32 = 111;
    let mut db = test_db();
    for (id, target) in [
        (ENEMY_UP, EffectTarget::EnemyLeader),
        (OWN_UP, EffectTarget::OwnLeader),
    ] {
        db.insert(CardDef {
            id: CardId::new(id),
            name: format!("damage taken plus granter {id}"),
            class: Class::Abyss,
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities: vec![Ability::new(
                Trigger::Fanfare,
                Effect::Grant(target, Rewrite::DamageTakenPlus(1).into()),
            )],
            ..Default::default()
        });
    }
    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let hand_seg = spec
        .segments
        .iter()
        .find(|s| s.name == "my_hand")
        .expect("my_hand segment");
    let card_field_names = &hand_seg.fields[hand_seg.fields.len() - CARD_FEATS..];
    let idx_of = |name: &str| -> usize {
        card_field_names
            .iter()
            .position(|f| f == name)
            .unwrap_or_else(|| panic!("missing card feature {name}"))
    };
    let enemy = enc.card_features(CardId::new(ENEMY_UP));
    let own = enc.card_features(CardId::new(OWN_UP));
    assert_eq!(enemy[idx_of("card_enemy_leader_damage_up")], 1.0);
    assert_eq!(own[idx_of("card_enemy_leader_damage_up")], 0.0);
    assert_eq!(own[idx_of("card_grant_rewrite_count")], 0.1);
}

// 【スペルブースト】：カードの特徴と手札の枠の特徴。
#[test]
fn test_spellboost_features_and_hand_slots() {
    const BOOSTED: u32 = 70;
    let mut db = test_db();
    db.insert(CardDef {
        id: CardId::new(BOOSTED),
        name: "spellboost card".to_string(),
        class: Class::Rune,
        kind: CardKind::Follower,
        cost: 2,
        atk: 2,
        life: 2,
        has_spellboost: true,
        abilities: vec![
            Ability::new(
                Trigger::spellboosted(),
                Effect::Spellboost(EffectTarget::AllyHandCards, 2.into()),
            ),
            Ability::new(Trigger::spellboosted(), Effect::RaiseX(1)),
        ],
        ..Default::default()
    });
    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let hand_seg = spec
        .segments
        .iter()
        .find(|s| s.name == "my_hand")
        .expect("my_hand segment");
    let card_field_names = &hand_seg.fields[hand_seg.fields.len() - CARD_FEATS..];
    let idx_of = |name: &str| -> usize {
        card_field_names
            .iter()
            .position(|f| f == name)
            .unwrap_or_else(|| panic!("missing card feature {name}"))
    };
    let feats = enc.card_features(CardId::new(BOOSTED));
    assert_eq!(feats[idx_of("card_watch_event_spellboosted")], 1.0);
    assert_eq!(feats[idx_of("card_watch_actor_this")], 1.0);
    assert_eq!(feats[idx_of("card_watch_zone_hand")], 1.0);
    assert_eq!(feats[idx_of("card_watch_zone_deck")], 1.0);
    assert_eq!(feats[idx_of("card_has_spellboost")], 1.0);
    assert!((feats[idx_of("card_spellboost_total")] - 0.2).abs() < 1e-6);
    assert!((feats[idx_of("card_raise_x")] - 0.1).abs() < 1e-6);

    // 自分の手札はスペルブーストの回数を出す。相手の手札は枚数しか出さないので、相手の回数は数値化に無い [rule:spellboost.count-hidden]。
    let deck = make_deck(30);
    let mut game = Game::new(&db, [deck.clone(), deck], 3).unwrap();
    game.phase = Phase::Main(Seat::First);
    game.players[Seat::First.index()].hand =
        vec![ReserveCard::new(test_id(10), CardId::new(BOOSTED))];
    game.players[Seat::First.index()].hand[0]
        .state_mut()
        .spellboosts = 4;
    game.players[Seat::Second.index()].hand = vec![ReserveCard::new(test_id(11), CardId::new(20))];
    game.players[Seat::Second.index()].hand[0]
        .state_mut()
        .spellboosts = 2;

    let mut floats = vec![0.0f32; spec.float_len];
    let mut cards = vec![0i32; spec.card_slots];
    enc.encode_into(&db, &game, Seat::First, &mut floats, &mut cards);

    let my = spec.segments.iter().find(|s| s.name == "my_hand").unwrap();
    let my_idx = my.fields.iter().position(|f| f == "spellboosts").unwrap();
    assert!(
        (floats[my.offset + my_idx] - 0.4).abs() < 1e-6,
        "count / 10"
    );
    let opp = spec.segments.iter().find(|s| s.name == "opp").unwrap();
    let hand_idx = opp.fields.iter().position(|f| f == "hand").unwrap();
    assert!((floats[opp.offset + hand_idx] - 1.0 / 9.0).abs() < 1e-6);
}

// 【土の印】と【証拠】：カードの特徴と盤面の枠の印。
#[test]
fn test_sigil_features_and_board_slots() {
    const SIGIL_AMULET: u32 = 71;
    const CLUE_AMULET: u32 = 72;
    let mut db = test_db();
    db.insert(CardDef {
        id: CardId::new(SIGIL_AMULET),
        name: "sigil amulet".to_string(),
        class: Class::Rune,
        kind: CardKind::Amulet,
        cost: 1,
        tribes: cardsim_core::Tribes::EARTH_SIGIL,
        abilities: vec![
            Ability::new(
                Trigger::Fanfare,
                Effect::AddEarthSigils {
                    token: CardId::new(10),
                    count: 2,
                },
            ),
            Ability::new(
                Watch::on(Event::EarthRite).by(Actor::Ally).at(Zone::HAND),
                Effect::ModifyCost(EffectTarget::This, -1),
            ),
        ],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(CLUE_AMULET),
        name: "clue amulet".to_string(),
        class: Class::Neutral,
        kind: CardKind::Amulet,
        cost: 1,
        tribes: cardsim_core::Tribes::CLUE,
        abilities: vec![
            Ability::new(
                Watch::on(Event::Banished),
                Effect::Heal(EffectTarget::OwnLeader, 2.into()),
            ),
            Ability::new(
                Trigger::Engage(1),
                Effect::ConsumeSigil {
                    kind: SigilKind::Clue,
                    count: 1,
                    then: None,
                },
            ),
        ],
        ..Default::default()
    });
    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let hand_seg = spec
        .segments
        .iter()
        .find(|s| s.name == "my_hand")
        .expect("my_hand segment");
    let card_field_names = &hand_seg.fields[hand_seg.fields.len() - CARD_FEATS..];
    let idx_of = |name: &str| -> usize {
        card_field_names
            .iter()
            .position(|f| f == name)
            .unwrap_or_else(|| panic!("missing card feature {name}"))
    };
    let feats = enc.card_features(CardId::new(SIGIL_AMULET));
    assert_eq!(feats[idx_of("card_is_earth_sigil")], 1.0);
    assert_eq!(feats[idx_of("card_is_clue")], 0.0);
    assert_eq!(feats[idx_of("card_watch_event_earth_rite")], 1.0);
    assert!((feats[idx_of("card_sigil_gain")] - 0.2).abs() < 1e-6);
    let clue_feats = enc.card_features(CardId::new(CLUE_AMULET));
    assert_eq!(clue_feats[idx_of("card_is_earth_sigil")], 0.0);
    assert_eq!(clue_feats[idx_of("card_is_clue")], 1.0);
    assert_eq!(clue_feats[idx_of("card_watch_event_banished")], 1.0);
    assert_eq!(clue_feats[idx_of("card_watch_actor_this")], 1.0);
    assert!((clue_feats[idx_of("card_sigil_spend")] - 0.1).abs() < 1e-6);

    // 印の数と種類は盤面の枠（自分・相手の両方）で、実機で見える公開情報 [rule:sigil.enter]。
    let deck = make_deck(30);
    let mut game = Game::new(&db, [deck.clone(), deck], 5).unwrap();
    game.phase = Phase::Main(Seat::First);
    let amulet_unit =
        |id: u32, card: u32, sigils: u8, turn: u32, tribes: cardsim_core::Tribes| Unit {
            id: test_id(id),
            card: CardId::new(card),
            kind: CardKind::Amulet,
            atk: 0,
            life: 0,
            max_life: 0,
            keywords: Keywords::NONE,
            atk_parts: Timed::settled(0),
            keyword_parts: Timed::settled(Keywords::NONE),
            evolution: Evolution::None,
            entered_turn: turn,
            destroyed: false,
            attacks: 0,
            countdown: None,
            sigils,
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
            tribes,
        };
    game.players[Seat::First.index()].board = vec![amulet_unit(
        200,
        SIGIL_AMULET,
        3,
        2,
        cardsim_core::Tribes::EARTH_SIGIL,
    )];
    game.players[Seat::Second.index()].board = vec![amulet_unit(
        300,
        CLUE_AMULET,
        1,
        2,
        cardsim_core::Tribes::CLUE,
    )];

    let mut floats = vec![0.0f32; spec.float_len];
    let mut cards = vec![0i32; spec.card_slots];
    enc.encode_into(&db, &game, Seat::First, &mut floats, &mut cards);
    let field = |seg: &str, elem: usize, name: &str| {
        let s = spec.segments.iter().find(|s| s.name == seg).unwrap();
        floats[s.offset + elem * s.fields.len() + s.fields.iter().position(|f| f == name).unwrap()]
    };
    assert!(
        (field("my_board", 0, "sigils") - 0.3).abs() < 1e-6,
        "3 / 10"
    );
    assert_eq!(field("my_board", 0, "sigil_earth"), 1.0);
    assert_eq!(field("my_board", 0, "sigil_clue"), 0.0);
    assert!(
        (field("opp_board", 0, "sigils") - 0.1).abs() < 1e-6,
        "1 / 10"
    );
    assert_eq!(field("opp_board", 0, "sigil_earth"), 0.0);
    assert_eq!(field("opp_board", 0, "sigil_clue"), 1.0);
}

/// 働いた選択肢（`options_used`）は、相手の側の数値化にも出る [rule:visible.random-option]。
#[test]
fn the_opponent_option_used_bits_are_encoded() {
    let db = test_db();
    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let deck = make_deck(30);
    let mut game = Game::new(&db, [deck.clone(), deck], 5).unwrap();
    game.phase = Phase::Main(Seat::First);
    let option_unit = |options_used: u8| Unit {
        id: test_id(400),
        card: CardId::new(10),
        kind: CardKind::Follower,
        atk: 1,
        life: 1,
        max_life: 1,
        keywords: Keywords::NONE,
        atk_parts: Timed::settled(1),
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
        options_used,
        seq_step: 0,
        granted: Vec::new(),
        held: Held::ALL,
        hand_granted: 0,
        fused_public: false,
        copy_source: cardsim_core::InstanceId::NONE,
        board_loss: cardsim_core::BoardLoss::None,
        tribes: cardsim_core::Tribes::NONE,
    };
    game.players[Seat::Second.index()].board = vec![option_unit(0b101)];
    game.players[Seat::Second.index()]
        .leader_area
        .crests
        .push(cardsim_core::Crest {
            id: test_id(401),
            card: CardId::new(10),
            countdown: None,
            once_used: false,
            options_used: 0b010,
            seq_step: 0,
        });

    let mut floats = vec![0.0f32; spec.float_len];
    let mut cards = vec![0i32; spec.card_slots];
    enc.encode_into(&db, &game, Seat::First, &mut floats, &mut cards);
    let field = |seg: &str, elem: usize, name: &str| {
        let s = spec.segments.iter().find(|s| s.name == seg).unwrap();
        floats[s.offset + elem * s.fields.len() + s.fields.iter().position(|f| f == name).unwrap()]
    };

    assert_eq!(field("opp_board", 0, "option_0_used"), 1.0);
    assert_eq!(field("opp_board", 0, "option_1_used"), 0.0);
    assert_eq!(field("opp_board", 0, "option_2_used"), 1.0);
    assert_eq!(field("crests", 5, "option_0_used"), 0.0);
    assert_eq!(field("crests", 5, "option_1_used"), 1.0);
    assert_eq!(field("crests", 5, "option_2_used"), 0.0);
}

/// どちらの席から観測しても、自分と相手のクレストで次に働く選択肢の番号が分かる。
#[test]
fn the_crest_sequence_step_is_encoded_for_both_seats() {
    let db = test_db();
    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let deck = make_deck(30);
    let mut game = Game::new(&db, [deck.clone(), deck], 5).unwrap();
    game.phase = Phase::Main(Seat::First);
    for (seat, seq_step) in [(Seat::First, 1u8), (Seat::Second, 2u8)] {
        game.players[seat.index()]
            .leader_area
            .crests
            .push(cardsim_core::Crest {
                id: test_id(400 + u32::from(seq_step)),
                card: CardId::new(10),
                countdown: None,
                once_used: false,
                options_used: 0,
                seq_step,
            });
    }

    for (viewer, own, opponent) in [(Seat::First, 1.0, 2.0), (Seat::Second, 2.0, 1.0)] {
        let mut floats = vec![0.0f32; spec.float_len];
        let mut cards = vec![0i32; spec.card_slots];
        enc.encode_into(&db, &game, viewer, &mut floats, &mut cards);
        let segment = spec.segments.iter().find(|s| s.name == "crests").unwrap();
        let column = segment.fields.iter().position(|f| f == "seq_step").unwrap();
        let field = |elem: usize| floats[segment.offset + elem * segment.fields.len() + column];
        // クレストの枠は観測者の5つ、相手の5つの順。場の欄と同じく3で割る。
        assert_eq!(field(0), own / 3.0, "{viewer:?}");
        assert_eq!(field(5), opponent / 3.0, "{viewer:?}");
        assert_eq!(field(1), 0.0, "{viewer:?}: an empty slot");
    }
}

/// 結果を隠す選択肢が手札に与えたキーワードは、どちらの席の数値化にも出ない [rule:visible.random-option-hidden]。
#[test]
fn a_hidden_option_keyword_is_not_encoded_for_either_seat() {
    use belief_common::{ADDED_TOKEN, PRIVATE_OPTION_SPELL};
    use cardsim_belief::PlayerKnowledge;
    use cardsim_core::RandomValue;

    let db = belief_common::db();
    let mut base = belief_common::world(
        &db,
        &[],
        &[1; 6],
        &[PRIVATE_OPTION_SPELL, 1, 2],
        &[3, 3, 3],
        1,
    );
    belief_common::end_turn(&mut base, &db);
    // 同じ盤面から、選ぶキーワードだけを変えた2つの対局。
    let picked = |choice: u8| {
        let mut game = base.clone();
        belief_common::play_with(
            &mut game,
            &db,
            Seat::Second,
            PRIVATE_OPTION_SPELL,
            vec![RandomValue::Choice(choice)],
        );
        game
    };
    let bane = picked(0);
    let ward = picked(1);
    let keyword = |game: &Game| {
        game.player(Seat::Second)
            .hand
            .iter()
            .find(|h| h.card() == CardId::new(ADDED_TOKEN))
            .map(|h| h.state().keywords)
    };
    assert_eq!(keyword(&bane), Some(Keywords::BANE));
    assert_eq!(keyword(&ward), Some(Keywords::WARD));

    // 持ち主だけが結果を知る。
    assert_ne!(
        PlayerKnowledge::observe(&bane, Seat::Second).expect("knowledge"),
        PlayerKnowledge::observe(&ward, Seat::Second).expect("knowledge")
    );
    assert_eq!(
        PlayerKnowledge::observe(&bane, Seat::First).expect("knowledge"),
        PlayerKnowledge::observe(&ward, Seat::First).expect("knowledge")
    );

    // 手札のキーワードはどちらの席の数値化にも欄が無い。
    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let encode = |game: &Game, viewer: Seat| {
        let mut floats = vec![0.0f32; spec.float_len];
        let mut cards = vec![0i32; spec.card_slots];
        enc.encode_into(&db, game, viewer, &mut floats, &mut cards);
        (floats, cards)
    };
    assert_eq!(encode(&bane, Seat::First), encode(&ward, Seat::First));
    assert_eq!(encode(&bane, Seat::Second), encode(&ward, Seat::Second));
}

/// 観測者が見る数値化で、2つの盤面が違う欄の名前。
fn differing_fields(spec: &Spec, a: &[f32], b: &[f32]) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for seg in &spec.segments {
        for pos in 0..seg.len {
            if a[seg.offset + pos] != b[seg.offset + pos] {
                let field = &seg.fields[pos % seg.fields.len()];
                names.insert(format!("{}.{field}", seg.name));
            }
        }
    }
    names
}

/// ランダムな合法手で対局を進めて手札・場・墓場の状態を変える。
fn random_midgame(db: &CardDb, seed: u64, steps: usize) -> Game {
    let deck = make_deck(30);
    let mut game = Game::new(db, [deck.clone(), deck], seed).unwrap();
    let mut rng = Rng::new(seed ^ 0x3e7);
    for _ in 0..steps {
        if game.is_over() {
            break;
        }
        let legal = game.legal_actions(db);
        let a = legal[rng.below(legal.len())];
        game.step(db, a).unwrap();
    }
    game
}

/// `game` の観測者 `viewer` について、同じ知識から作った候補（5つの seed）の数値化が真の盤面の数値化と全欄で等しいことを確かめる。
/// 観測できない決定点（相手が選択中）は比べない。
fn assert_candidate_observations_equal(db: &CardDb, game: &Game, viewer: Seat) -> usize {
    use cardsim_belief::{KnownList, PlayerKnowledge, generate, open_decklist};

    let enc = Encoder::new(db);
    let spec = enc.spec();
    let Ok(knowledge) = PlayerKnowledge::observe(game, viewer) else {
        return 0;
    };
    let prior = KnownList::new(open_decklist(game, viewer).expect("a sealed game"));
    let mut base_floats = vec![0.0f32; spec.float_len];
    let mut base_cards = vec![0i32; spec.card_slots];
    enc.encode_into(db, game, viewer, &mut base_floats, &mut base_cards);
    for seed in [1u64, 2, 77, 12345, 999_999] {
        let candidate = generate(db, &knowledge, &prior, seed).expect("a candidate");
        let mut floats = vec![0.0f32; spec.float_len];
        let mut cards = vec![0i32; spec.card_slots];
        enc.encode_into(db, &candidate.game, viewer, &mut floats, &mut cards);
        assert_eq!(
            base_cards, cards,
            "card slots differ for viewer {viewer:?} seed {seed}"
        );
        let names = differing_fields(spec, &base_floats, &floats);
        assert!(
            names.is_empty(),
            "viewer {viewer:?} seed {seed}: the candidate differs in {names:?}"
        );
    }
    5
}

// 知識だけから作った候補の数値化は、真の盤面の数値化と全欄で等しい。
// 盤面には、途中までランダムに進めた盤面と、後攻が手札の1枚を選んでコストを下げる2つの盤面を使う。
// 後者は、選んだ個体によって相手の手札の隠れた状態が変わる盤面。
#[test]
fn the_candidate_observation_equals_the_truth() {
    let mut compared = 0;

    let db = test_db();
    for game_seed in 0..16u64 {
        let game = random_midgame(&db, game_seed, 10 + 3 * game_seed as usize);
        if game.is_over() {
            continue;
        }
        for viewer in [Seat::First, Seat::Second] {
            compared += assert_candidate_observations_equal(&db, &game, viewer);
        }
    }
    assert!(compared >= 50, "only {compared} candidates were compared");

    // 後攻が手札から1枚を選んでコストを下げる。選んだ個体が違う2つの盤面。
    use belief_common::{FAT, HEAVY, PICK_SPELL, choose_hand, end_turn, play, world};
    let db = belief_common::db();
    let hand = [PICK_SPELL, FAT, HEAVY, 1];
    let build = |picked: usize| {
        let mut game = world(&db, &[1, 2, 3], &[1; 6], &hand, &[3, 3, 3], 1);
        game.players[Seat::Second.index()].max_pp = 2;
        end_turn(&mut game, &db);
        play(&mut game, &db, Seat::Second, PICK_SPELL);
        choose_hand(&mut game, &db, picked);
        end_turn(&mut game, &db);
        game
    };
    let boards = [build(0), build(2)];
    let hand_costs = |game: &Game| -> Vec<i32> {
        game.player(Seat::Second)
            .hand
            .iter()
            .map(|h| h.state().cost.permanent())
            .collect()
    };
    assert_ne!(
        hand_costs(&boards[0]),
        hand_costs(&boards[1]),
        "the picked card changes the hidden cost of the opponent's hand"
    );
    for game in &boards {
        assert!(assert_candidate_observations_equal(&db, game, Seat::First) > 0);
    }
}

/// 付与と喪失のテストの盤面を、先攻の観測者の決定点まで進めるための小さな手順。
mod unit_changes {
    use super::belief_common::*;
    use super::*;
    use cardsim_belief::{KnownList, PlayerKnowledge, generate, open_decklist};
    use cardsim_core::{Action, Pick};

    /// 後攻がカードを1枚プレイする。
    fn second_plays(game: &mut Game, db: &CardDb, card: u32) {
        play(game, db, Seat::Second, card);
    }

    /// 後攻の手札のカード `picked` を選ぶ。
    fn second_picks(game: &mut Game, db: &CardDb, picked: u32) {
        let hand = hand_index(game, Seat::Second, picked);
        choose_hand(game, db, hand);
    }

    /// `viewer` から見た `opp_board` の0番の欄。
    fn opp_field(db: &CardDb, game: &Game, viewer: Seat, name: &str) -> f32 {
        board_field(db, game, viewer, "opp_board", name)
    }

    /// `viewer` から見た `my_board` の0番の欄。
    fn my_field(db: &CardDb, game: &Game, viewer: Seat, name: &str) -> f32 {
        board_field(db, game, viewer, "my_board", name)
    }

    fn board_field(db: &CardDb, game: &Game, viewer: Seat, segment: &str, name: &str) -> f32 {
        let enc = Encoder::new(db);
        let spec = enc.spec();
        let mut floats = vec![0.0f32; spec.float_len];
        let mut cards = vec![0i32; spec.card_slots];
        enc.encode_into(db, game, viewer, &mut floats, &mut cards);
        let s = spec.segments.iter().find(|s| s.name == segment).unwrap();
        floats[s.offset + s.fields.iter().position(|f| f == name).unwrap()]
    }

    /// 同じ知識から作った候補を集める。
    fn candidates(db: &CardDb, game: &Game) -> Vec<Game> {
        let knowledge = PlayerKnowledge::observe(game, Seat::First).expect("knowledge");
        let prior = KnownList::new(open_decklist(game, Seat::First).expect("a sealed game"));
        [1u64, 2, 3, 4, 5]
            .map(|seed| {
                generate(db, &knowledge, &prior, seed)
                    .expect("a candidate")
                    .game
            })
            .to_vec()
    }

    /// 手札で付与された【ラストワード】は、カードが場に出ると両プレイヤーの観測に出る [rule:copy.steal-reveals]。
    #[test]
    fn a_last_word_given_in_the_hand_is_visible_on_the_board() {
        let db = db();
        let hand = [HAND_GRANT_SPELL, FAT, HEAVY];
        let mut game = world(&db, &[1, 2, 3], &[1; 6], &hand, &[3, 3, 3], 1);
        end_turn(&mut game, &db);
        second_plays(&mut game, &db, HAND_GRANT_SPELL);
        second_picks(&mut game, &db, FAT);
        second_plays(&mut game, &db, FAT);
        assert_eq!(game.player(Seat::Second).board[0].granted.len(), 1);
        assert!(my_field(&db, &game, Seat::Second, "granted_texts") > 0.0);
        end_turn(&mut game, &db);

        assert!(opp_field(&db, &game, Seat::First, "granted_texts") > 0.0);
        assert_eq!(
            opp_field(&db, &game, Seat::First, "granted_event_destroyed"),
            1.0
        );
        assert_eq!(
            opp_field(&db, &game, Seat::First, "granted_event_turn_end"),
            0.0
        );
        assert!(assert_candidate_observations_equal(&db, &game, Seat::First) > 0);
    }

    /// 手札で付与された【ラストワード】以外のテキストも、カードが場に出ると両プレイヤーの観測に出る [rule:copy.steal-reveals]。
    #[test]
    fn a_text_given_in_the_hand_that_is_not_last_words_is_visible_on_the_board() {
        let db = db();
        let hand = [HAND_OTHER_GRANT_SPELL, FAT, HEAVY];
        let mut game = world(&db, &[1, 2, 3], &[1; 6], &hand, &[3, 3, 3], 1);
        end_turn(&mut game, &db);
        second_plays(&mut game, &db, HAND_OTHER_GRANT_SPELL);
        second_picks(&mut game, &db, FAT);
        second_plays(&mut game, &db, FAT);
        assert_eq!(game.player(Seat::Second).board[0].granted.len(), 1);
        assert_eq!(game.player(Seat::Second).board[0].hand_granted, 1);
        assert!(my_field(&db, &game, Seat::Second, "granted_texts") > 0.0);
        end_turn(&mut game, &db);

        assert!(opp_field(&db, &game, Seat::First, "granted_texts") > 0.0);
        assert_eq!(
            opp_field(&db, &game, Seat::First, "granted_event_turn_end"),
            1.0
        );
        assert_eq!(
            opp_field(&db, &game, Seat::First, "granted_event_destroyed"),
            0.0
        );
        assert!(assert_candidate_observations_equal(&db, &game, Seat::First) > 0);
    }

    /// 手札で失った【ラストワード】は、相手の数値化に出ない。
    #[test]
    fn last_words_lost_in_the_hand_stay_hidden_on_the_board() {
        let db = db();
        let hand = [HAND_LOSE_WORDS_SPELL, LAST_WORDS_FOLLOWER, HEAVY];
        let mut game = world(&db, &[1, 2, 3], &[1; 6], &hand, &[3, 3, 3], 1);
        end_turn(&mut game, &db);
        second_plays(&mut game, &db, HAND_LOSE_WORDS_SPELL);
        second_picks(&mut game, &db, LAST_WORDS_FOLLOWER);
        second_plays(&mut game, &db, LAST_WORDS_FOLLOWER);
        assert!(game.player(Seat::Second).board[0].lost_last_words(&db));
        end_turn(&mut game, &db);

        assert_eq!(opp_field(&db, &game, Seat::First, "lost_last_words"), 0.0);
        assert_eq!(opp_field(&db, &game, Seat::First, "lost_abilities"), 0.0);
        assert!(assert_candidate_observations_equal(&db, &game, Seat::First) > 0);
    }

    /// 自身のコピーは手札で付与されたテキストも引き継ぐ。候補でもコピー元とコピーの付与テキストは一致する。
    #[test]
    fn a_candidate_copy_keeps_the_hand_state_chosen_for_its_source() {
        let db = db();
        let hand = [HAND_GRANT_SPELL, SELF_COPIER, HEAVY];
        let mut game = world(&db, &[1, 2, 3], &[1; 6], &hand, &[3, 3, 3], 1);
        end_turn(&mut game, &db);
        second_plays(&mut game, &db, HAND_GRANT_SPELL);
        second_picks(&mut game, &db, SELF_COPIER);
        second_plays(&mut game, &db, SELF_COPIER);
        let board = &game.player(Seat::Second).board;
        assert_eq!(board.len(), 2);
        assert_eq!(board[1].copy_source, board[0].id);
        assert_eq!(board[1].granted.len(), 1);
        end_turn(&mut game, &db);

        assert!(assert_candidate_observations_equal(&db, &game, Seat::First) > 0);
        let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
        let prior = KnownList::new(open_decklist(&game, Seat::First).expect("a sealed game"));
        let mut given = 0;
        for seed in 0..40u64 {
            let candidate = generate(&db, &knowledge, &prior, seed)
                .expect("a candidate")
                .game;
            let board = &candidate.player(Seat::Second).board;
            assert_eq!(board[0].granted, board[1].granted, "seed {seed}");
            assert_eq!(board[0].hand_granted, board[1].hand_granted, "seed {seed}");
            given += usize::from(!board[0].granted.is_empty());
        }
        assert!(
            given > 0,
            "some candidate gives the text to the played card"
        );
    }

    /// 奪ったコピーの手札の分は両プレイヤーに見える [rule:copy.steal-reveals]。
    #[test]
    fn a_stolen_copy_shows_the_hand_state_to_both_players() {
        let db = db();
        // 手札で与えたテキスト。
        let hand = [HAND_GRANT_SPELL, FAT, HEAVY];
        let mut game = world(&db, &[STEAL_SPELL, 2], &[1; 6], &hand, &[3, 3, 3], 1);
        end_turn(&mut game, &db);
        second_plays(&mut game, &db, HAND_GRANT_SPELL);
        second_picks(&mut game, &db, FAT);
        second_plays(&mut game, &db, FAT);
        end_turn(&mut game, &db);
        play(&mut game, &db, Seat::First, STEAL_SPELL);
        game.step(&db, Action::Choose(Pick::Enemy(0)))
            .expect("choose the follower");
        let unit = &game.player(Seat::First).board[0];
        assert_eq!((unit.granted.len(), unit.hand_granted), (1, 0));
        assert_eq!(unit.copy_source, cardsim_core::InstanceId::NONE);
        assert!(my_field(&db, &game, Seat::First, "granted_texts") > 0.0);
        let truth = unit.granted.clone();
        end_turn(&mut game, &db);
        assert!(opp_field(&db, &game, Seat::Second, "granted_texts") > 0.0);
        assert!(assert_candidate_observations_equal(&db, &game, Seat::Second) > 0);
        let knowledge = PlayerKnowledge::observe(&game, Seat::Second).expect("knowledge");
        let prior = KnownList::new(open_decklist(&game, Seat::Second).expect("a sealed game"));
        let made = generate(&db, &knowledge, &prior, 1)
            .expect("a candidate")
            .game;
        assert_eq!(made.player(Seat::First).board[0].granted, truth);

        // 手札で失った【ラストワード】。
        let hand = [HAND_LOSE_WORDS_SPELL, LAST_WORDS_FOLLOWER, HEAVY];
        let mut game = world(&db, &[STEAL_SPELL, 2], &[1; 6], &hand, &[3, 3, 3], 1);
        end_turn(&mut game, &db);
        second_plays(&mut game, &db, HAND_LOSE_WORDS_SPELL);
        second_picks(&mut game, &db, LAST_WORDS_FOLLOWER);
        second_plays(&mut game, &db, LAST_WORDS_FOLLOWER);
        end_turn(&mut game, &db);
        play(&mut game, &db, Seat::First, STEAL_SPELL);
        game.step(&db, Action::Choose(Pick::Enemy(0)))
            .expect("choose the follower");
        let held = game.player(Seat::First).board[0].held;
        end_turn(&mut game, &db);
        assert_eq!(opp_field(&db, &game, Seat::Second, "lost_last_words"), 1.0);
        let knowledge = PlayerKnowledge::observe(&game, Seat::Second).expect("knowledge");
        let prior = KnownList::new(open_decklist(&game, Seat::Second).expect("a sealed game"));
        let made = generate(&db, &knowledge, &prior, 1)
            .expect("a candidate")
            .game;
        assert_eq!(made.player(Seat::First).board[0].held, held);
    }

    /// 奪ったコピーの融合の種類の数は、元の持ち主の候補にも残る [rule:copy.steal-reveals]。
    #[test]
    fn a_stolen_copy_keeps_its_fused_kinds_in_the_candidates() {
        let mut db = db();
        // 場でも働く能力が数を読むカードだけが、奪われた後も数を残す。
        let counts = Effect::Draw(Value::FusedKinds);
        db.insert(CardDef {
            abilities: vec![Ability::new(Trigger::SuperEvolve, counts)],
            ..db.get(CardId::new(FAT)).clone()
        });
        let mut game = world(
            &db,
            &[STEAL_SPELL, 2],
            &[1; 6],
            &[FAT, HEAVY],
            &[3, 3, 3],
            1,
        );
        end_turn(&mut game, &db);
        second_plays(&mut game, &db, FAT);
        game.players[Seat::Second.index()].board[0].fused_kinds = 2;
        end_turn(&mut game, &db);
        play(&mut game, &db, Seat::First, STEAL_SPELL);
        game.step(&db, Action::Choose(Pick::Enemy(0)))
            .expect("choose the follower");
        assert!(game.player(Seat::First).board[0].fused_public);
        end_turn(&mut game, &db);
        let knowledge = PlayerKnowledge::observe(&game, Seat::Second).expect("knowledge");
        let prior = KnownList::new(open_decklist(&game, Seat::Second).expect("a sealed game"));
        let made = generate(&db, &knowledge, &prior, 1)
            .expect("a candidate")
            .game;
        assert_eq!(made.player(Seat::First).board[0].fused_kinds, 2);
    }

    /// 手札のカードのコピーは、コピー元の個体が見えないので非公開の状態を近似する。
    /// 公開された付与テキストは候補のコピーにもそのまま写す。
    #[test]
    fn a_copy_of_a_hand_card_is_an_approximation() {
        let db = db();
        let hand = [HAND_GRANT_SPELL, HAND_COPY_SPELL, FAT, HEAVY];
        let mut game = world(&db, &[1, 2, 3], &[1; 6], &hand, &[3, 3, 3], 1);
        end_turn(&mut game, &db);
        second_plays(&mut game, &db, HAND_GRANT_SPELL);
        second_picks(&mut game, &db, FAT);
        second_plays(&mut game, &db, HAND_COPY_SPELL);
        second_picks(&mut game, &db, FAT);
        let unit = &game.player(Seat::Second).board[0];
        assert_eq!(unit.copy_source, cardsim_core::InstanceId::HAND_COPY);
        assert_eq!((unit.granted.len(), unit.hand_granted), (1, 1));
        let truth = unit.granted.clone();
        end_turn(&mut game, &db);

        assert!(opp_field(&db, &game, Seat::First, "granted_texts") > 0.0);
        assert!(assert_candidate_observations_equal(&db, &game, Seat::First) > 0);
        let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
        let prior = KnownList::new(open_decklist(&game, Seat::First).expect("a sealed game"));
        let candidate = generate(&db, &knowledge, &prior, 1).expect("a candidate");
        assert!(
            candidate
                .approximations
                .iter()
                .any(|a| a.kind == cardsim_belief::ApproxKind::HandCopyState)
        );
        assert_eq!(
            candidate.game.player(Seat::Second).board[0].granted,
            truth,
            "the public granted text stays on the copy"
        );
    }

    /// 場で与えられたテキストは数値化に出て、候補のユニットも持つ。
    #[test]
    fn a_text_given_on_the_board_is_public_and_kept_by_the_candidates() {
        let db = db();
        let hand = [BOARD_GRANT_SPELL, FAT];
        let mut game = world(&db, &[1, 2, 3], &[1; 6], &hand, &[3, 3, 3], 1);
        end_turn(&mut game, &db);
        second_plays(&mut game, &db, FAT);
        second_plays(&mut game, &db, BOARD_GRANT_SPELL);
        game.step(&db, Action::Choose(Pick::Ally(0)))
            .expect("choose the follower");
        end_turn(&mut game, &db);

        assert!(opp_field(&db, &game, Seat::First, "granted_texts") > 0.0);
        assert!(assert_candidate_observations_equal(&db, &game, Seat::First) > 0);
        let truth = &game.player(Seat::Second).board[0].granted;
        for candidate in candidates(&db, &game) {
            assert_eq!(&candidate.player(Seat::Second).board[0].granted, truth);
        }
    }

    /// 場で失った能力は数値化に出て、候補のユニットも失う。手札で与えられたテキストも一緒に消える。
    #[test]
    fn abilities_lost_on_the_board_are_public_and_lost_by_the_candidates() {
        let db = db();
        for (spell, field_name) in [
            (BOARD_LOSE_WORDS_SPELL, "lost_last_words"),
            (BOARD_SILENCE_SPELL, "lost_abilities"),
        ] {
            // 手札の2枚のどちらに与えたかは先攻に分からない。場に出たカードは印刷の能力に `Trigger::last_words()` を持つ。
            let hand = [HAND_GRANT_SPELL, LAST_WORDS_FOLLOWER, HEAVY];
            let mut game = world(&db, &[spell, 2, 3], &[1; 6], &hand, &[3, 3, 3], 1);
            end_turn(&mut game, &db);
            second_plays(&mut game, &db, HAND_GRANT_SPELL);
            second_picks(&mut game, &db, LAST_WORDS_FOLLOWER);
            second_plays(&mut game, &db, LAST_WORDS_FOLLOWER);
            end_turn(&mut game, &db);
            assert_eq!(opp_field(&db, &game, Seat::First, field_name), 0.0);

            play(&mut game, &db, Seat::First, spell);
            game.step(&db, Action::Choose(Pick::Enemy(0)))
                .expect("choose the follower");

            let unit = &game.player(Seat::Second).board[0];
            assert!(unit.granted.is_empty(), "the given last words are gone");
            assert_eq!(unit.hand_granted, 0);
            assert_eq!(opp_field(&db, &game, Seat::First, field_name), 1.0);
            assert!(assert_candidate_observations_equal(&db, &game, Seat::First) > 0);
            for candidate in candidates(&db, &game) {
                let made = &candidate.player(Seat::Second).board[0];
                assert!(
                    made.granted.is_empty(),
                    "{spell}: the candidate keeps a text"
                );
                assert_eq!(made.held, unit.held, "{spell}");
                assert_eq!(made.board_loss, unit.board_loss, "{spell}");
            }
        }
    }

    /// 場で与えられたテキストは、手札で与えられたテキストの数を変えない。【ラストワード】の喪失で数が揃う。
    #[test]
    fn the_count_of_hand_texts_survives_board_changes() {
        let db = db();
        let hand = [HAND_GRANT_SPELL, BOARD_GRANT_SPELL, FAT, HEAVY];
        let mut game = world(
            &db,
            &[BOARD_LOSE_WORDS_SPELL, 2],
            &[1; 6],
            &hand,
            &[3, 3, 3],
            1,
        );
        end_turn(&mut game, &db);
        second_plays(&mut game, &db, HAND_GRANT_SPELL);
        second_picks(&mut game, &db, FAT);
        second_plays(&mut game, &db, FAT);
        second_plays(&mut game, &db, BOARD_GRANT_SPELL);
        game.step(&db, Action::Choose(Pick::Ally(0)))
            .expect("choose the follower");
        let unit = &game.player(Seat::Second).board[0];
        assert_eq!((unit.granted.len(), unit.hand_granted), (2, 1));
        assert_eq!(unit.board_granted().len(), 1);
        end_turn(&mut game, &db);
        assert!((opp_field(&db, &game, Seat::First, "granted_texts") - 2.0 / 3.0).abs() < 1e-6);
        assert!(assert_candidate_observations_equal(&db, &game, Seat::First) > 0);

        play(&mut game, &db, Seat::First, BOARD_LOSE_WORDS_SPELL);
        game.step(&db, Action::Choose(Pick::Enemy(0)))
            .expect("choose the follower");
        let unit = &game.player(Seat::Second).board[0];
        assert_eq!((unit.granted.len(), unit.hand_granted), (0, 0));
    }
}

/// 相手の手札とデッキのカードの種類だけを入れ替える。領域の状態は保つ。
/// 見ている側に種類が分かる、手札での攻撃力・体力の変化、失った【ラストワード】、【融合】を持つカードは動かさない。
fn swap_hidden_kinds(game: &Game, viewer: Seat, seed: u64) -> Game {
    let mut g = game.clone();
    let visible = |h: &ReserveCard| {
        h.state().atk_mod != 0
            || h.state().life_mod != 0
            || h.lost_last_words()
            || !h.state().fused.is_empty()
    };
    let op = &mut g.players[viewer.other().index()];
    let mut pool: Vec<CardId> = Vec::new();
    for h in op.hand.iter().filter(|h| !visible(h)) {
        pool.push(h.card());
    }
    let mut deck: Vec<ReserveCard> = op.deck.iter().cloned().collect();
    for h in deck.iter().filter(|h| !visible(h)) {
        pool.push(h.card());
    }
    let mut rng = Rng::new(seed);
    rng.shuffle(&mut pool);
    for h in op.hand.iter_mut().filter(|h| !visible(h)) {
        let card = pool.pop().expect("the pool holds every hidden card");
        *h = ReserveCard::with_state(h.id, card, std::mem::take(h.state_mut()));
    }
    for h in deck.iter_mut().filter(|h| !visible(h)) {
        let card = pool.pop().expect("the pool holds every hidden card");
        *h = ReserveCard::with_state(h.id, card, std::mem::take(h.state_mut()));
    }
    op.deck = deck.into();
    g
}

// 相手の手札とデッキのカードの種類を入れ替えても、観測者の数値化は変わらない（相手のカードの種類を読まない）。
#[test]
fn test_observation_does_not_read_the_opponent_card_kinds() {
    let db = test_db();
    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let game = random_midgame(&db, 42, 25);
    assert!(!game.is_over());
    for viewer in [Seat::First, Seat::Second] {
        let mut base_floats = vec![0.0f32; spec.float_len];
        let mut base_cards = vec![0i32; spec.card_slots];
        enc.encode_into(&db, &game, viewer, &mut base_floats, &mut base_cards);
        for seed in [1u64, 2, 77, 12345, 999_999] {
            let swapped = swap_hidden_kinds(&game, viewer, seed);
            let mut floats = vec![0.0f32; spec.float_len];
            let mut cards = vec![0i32; spec.card_slots];
            enc.encode_into(&db, &swapped, viewer, &mut floats, &mut cards);
            assert_eq!(
                base_cards, cards,
                "card slots leaked hidden info for viewer {viewer:?} seed {seed}"
            );
            assert_eq!(
                base_floats, floats,
                "float features leaked hidden info for viewer {viewer:?} seed {seed}"
            );
        }
    }
}

/// 相手のエクストラPPの有効化は、消費が確定するまで相手の席の数値化に出ない。
#[test]
fn the_opponent_extra_pp_arm_is_hidden_until_the_pp_is_spent() {
    let db = test_db();
    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let deck = make_deck(30);
    let mut game = Game::new(&db, [deck.clone(), deck], 7).expect("valid decks");
    game.phase = Phase::Main(Seat::Second);
    game.turn = 2;
    let second = &mut game.players[Seat::Second.index()];
    second.max_pp = 2;
    second.pp = 1;
    second.turns_taken = 1;
    second.extra_pp = true;
    second.hand = vec![ReserveCard::new(test_id(1), CardId::new(20))];

    let before = segment_values(&enc, spec, &db, &game, Seat::First, "opp");
    game.step(&db, Action::ArmExtraPp).expect("arm");
    let armed = segment_values(&enc, spec, &db, &game, Seat::First, "opp");
    assert_eq!(before, armed, "the opponent's seat does not show the arm");
    assert_eq!(
        segment_field(&enc, spec, &db, &game, Seat::First, "opp", "extra_pp_armed"),
        0.0
    );
    // 持ち主の席では、有効化した後も `extra_pp_armed` が1のまま。
    assert_eq!(
        segment_field(&enc, spec, &db, &game, Seat::Second, "me", "extra_pp_armed"),
        1.0
    );

    // 解除しても同じ。
    game.players[Seat::Second.index()].extra_pp_armed = false;
    let disarmed = segment_values(&enc, spec, &db, &game, Seat::First, "opp");
    assert_eq!(before, disarmed);

    // 有効化し直して消費すると、PPと権利の変化が見える。
    game.step(&db, Action::ArmExtraPp).expect("arm");
    game.step(&db, Action::Play { hand: 0 }).expect("play");
    let spent = segment_values(&enc, spec, &db, &game, Seat::First, "opp");
    assert_ne!(spent, before, "the spent PP is visible");
    assert_eq!(
        segment_field(&enc, spec, &db, &game, Seat::First, "opp", "extra_pp"),
        0.0
    );
    assert_eq!(
        segment_field(&enc, spec, &db, &game, Seat::First, "opp", "pp"),
        0.0
    );
}

#[test]
fn test_random_play_states_all_finite() {
    let db = test_db();
    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let deck = make_deck(30);

    let mut total_encoded = 0usize;
    let mut floats = vec![0.0f32; spec.float_len];
    let mut cards = vec![0i32; spec.card_slots];

    for seed in 1..=15u64 {
        let mut game = Game::new(&db, [deck.clone(), deck.clone()], seed).unwrap();
        let mut rng = Rng::new(seed ^ 0xdead_beef);

        while !game.is_over() && total_encoded < 600 {
            for viewer in [Seat::First, Seat::Second] {
                enc.encode_into(&db, &game, viewer, &mut floats, &mut cards);
                assert!(
                    floats.iter().all(|x| x.is_finite()),
                    "non-finite float in observation"
                );
                assert!(
                    cards.iter().all(|&c| c >= 0 && (c as usize) <= db.len()),
                    "card vocab index out of bounds"
                );
                total_encoded += 1;
            }
            let legal = game.legal_actions(&db);
            let action = legal[rng.below(legal.len())];
            game.step(&db, action).unwrap();
        }
        // 終局の状態の数値化も確かめる。
        for viewer in [Seat::First, Seat::Second] {
            enc.encode_into(&db, &game, viewer, &mut floats, &mut cards);
            assert!(floats.iter().all(|x| x.is_finite()));
        }
    }
    assert!(total_encoded >= 400);
}

#[test]
fn test_board_negative_atk_clamped_and_choosing_features() {
    let db = test_db();
    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let deck = make_deck(10);
    let mut game = Game::new(&db, [deck.clone(), deck], 1).unwrap();

    game.phase = Phase::Main(Seat::First);
    game.turn = 3;
    let p1 = &mut game.players[Seat::First.index()];
    p1.max_pp = 5;
    p1.pp = 5;
    p1.hand = vec![
        ReserveCard::new(test_id(100), CardId::new(50)), // `AllyHandFollower` を選ぶカード
        ReserveCard::new(test_id(101), CardId::new(20)), // 手札のフォロワー
    ];
    p1.board.push(Unit {
        id: test_id(200),
        card: CardId::new(10),
        kind: CardKind::Follower,
        atk: -3,
        life: 1,
        max_life: 1,
        keywords: Keywords::NONE,
        atk_parts: Timed::settled(-3),
        keyword_parts: Timed::settled(Keywords::NONE),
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

    // mentor をプレイすると、`AllyHandFollower` の選ぶ段階に入る。
    game.step(&db, cardsim_core::Action::Play { hand: 0 })
        .unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));

    let mut floats = vec![0.0f32; spec.float_len];
    let mut cards = vec![0i32; spec.card_slots];
    enc.encode_into(&db, &game, Seat::First, &mut floats, &mut cards);

    let global_seg = &spec.segments[0];
    let choosing_phase_idx = global_seg
        .fields
        .iter()
        .position(|f| f == "phase_choosing")
        .unwrap();
    let choosing_hand_idx = global_seg
        .fields
        .iter()
        .position(|f| f == "choosing_ally_hand")
        .unwrap();
    let choosing_rem_idx = global_seg
        .fields
        .iter()
        .position(|f| f == "choosing_remaining")
        .unwrap();

    assert_eq!(floats[global_seg.offset + choosing_phase_idx], 1.0);
    assert_eq!(floats[global_seg.offset + choosing_hand_idx], 1.0);
    assert!((floats[global_seg.offset + choosing_rem_idx] - 1.0 / 3.0).abs() < 1e-6);

    // 盤面の枠0の負の攻撃力は0.0に切り詰める [rule:stats.negative-attack]。
    let my_board_seg = spec.segments.iter().find(|s| s.name == "my_board").unwrap();
    let atk_idx = my_board_seg.fields.iter().position(|f| f == "atk").unwrap();
    assert_eq!(floats[my_board_seg.offset + atk_idx], 0.0);

    // 手札の枠0は選べる。
    let my_hand_seg = spec.segments.iter().find(|s| s.name == "my_hand").unwrap();
    let choosable_idx = my_hand_seg
        .fields
        .iter()
        .position(|f| f == "choosable")
        .unwrap();
    assert_eq!(floats[my_hand_seg.offset + choosable_idx], 1.0);
}

#[test]
fn test_mode_choosing_encodes_pending_card_and_mode_filter() {
    let mut db = test_db();
    db.insert(CardDef {
        id: CardId::new(70),
        name: "mode spell".to_string(),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![
            Ability::new(
                Trigger::Spell,
                Effect::Modes(vec![
                    Effect::Draw(1.into()),
                    Effect::Damage(EffectTarget::EnemyLeader, 1.into()),
                ]),
            )
            .choose(ChoiceFilter::Mode(2), 1),
        ],
        ..Default::default()
    });
    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let deck = make_deck(30);
    let mut game = Game::new(&db, [deck.clone(), deck], 3).unwrap();
    game.step(&db, cardsim_core::Action::Mulligan { swap: 0 })
        .unwrap();
    game.step(&db, cardsim_core::Action::Mulligan { swap: 0 })
        .unwrap();
    let me = &mut game.players[0];
    me.pp = 1;
    me.max_pp = 1;
    me.hand
        .push(ReserveCard::new(test_id(900), CardId::new(70)));
    let hand = me.hand.len() - 1;
    game.step(&db, cardsim_core::Action::Play { hand }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));

    let mut floats = vec![0.0f32; spec.float_len];
    let mut cards = vec![0i32; spec.card_slots];
    enc.encode_into(&db, &game, Seat::First, &mut floats, &mut cards);

    let field = |seg: &str, name: &str| {
        let s = spec.segments.iter().find(|s| s.name == seg).unwrap();
        floats[s.offset + s.fields.iter().position(|f| f == name).unwrap()]
    };
    assert_eq!(field("global", "choosing_mode"), 1.0);
    assert_eq!(field("pending", "present"), 1.0);
    assert_eq!(field("pending", "is_play"), 1.0);
    assert_eq!(field("pending", "mode_0_picked"), 0.0);
    assert_eq!(cards[19], enc.vocab().index(CardId::new(70)) as i32);

    // 選んでいる間は行動が決まっていないので、相手には保留中も出さない [rule:choose.pending-hidden]。
    let mut theirs = vec![0.0f32; spec.float_len];
    let mut their_cards = vec![0i32; spec.card_slots];
    enc.encode_into(&db, &game, Seat::Second, &mut theirs, &mut their_cards);
    let s = spec.segments.iter().find(|s| s.name == "pending").unwrap();
    let present = s.offset + s.fields.iter().position(|f| f == "present").unwrap();
    assert_eq!(theirs[present], 0.0, "the opponent sees nothing pending");
    assert_eq!(their_cards[19], 0, "the opponent does not see the card");
}

/// 融合の素材を選んでいる間は、相手には何も出ない [rule:fusion.target-while-choosing]。融合するカードも、素材の候補も、選んでいることも出さない。
#[test]
fn a_pending_fusion_target_is_hidden_from_the_opponent() {
    let mut db = test_db();
    db.insert(CardDef {
        id: CardId::new(80),
        name: "fusing follower".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(Trigger::Fused, Effect::Seq(vec![])).choose(
            ChoiceFilter::FusionMaterial(FusionFilter::Kind {
                kind: None,
                class: None,
                tribe: Tribes::NONE,
            }),
            8,
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(81),
        name: "material".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(82),
        name: "other material".to_string(),
        kind: CardKind::Follower,
        cost: 3,
        atk: 2,
        life: 2,
        ..Default::default()
    });
    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let deck = make_deck(10);
    let mut game = Game::new(&db, [deck.clone(), deck], 5).unwrap();
    game.phase = Phase::Main(Seat::First);
    game.turn = 1;
    game.players[0].pp = 1;
    game.players[0].max_pp = 1;
    game.players[0]
        .hand
        .push(ReserveCard::new(test_id(900), CardId::new(80)));
    game.players[0]
        .hand
        .push(ReserveCard::new(test_id(901), CardId::new(81)));
    let hand = game.players[0].hand.len() - 2;
    game.step(&db, cardsim_core::Action::Fuse { hand }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));

    let encode = |game: &Game, seat: Seat| {
        let mut floats = vec![0.0f32; spec.float_len];
        let mut cards = vec![0i32; spec.card_slots];
        enc.encode_into(&db, game, seat, &mut floats, &mut cards);
        (floats, cards)
    };
    let field = |floats: &[f32], seg: &str, name: &str| {
        let s = spec.segments.iter().find(|s| s.name == seg).unwrap();
        floats[s.offset + s.fields.iter().position(|f| f == name).unwrap()]
    };
    let (mine, my_cards) = encode(&game, Seat::First);
    let (theirs, their_cards) = encode(&game, Seat::Second);
    assert_eq!(field(&mine, "pending", "present"), 1.0);
    assert_eq!(
        my_cards[19],
        enc.vocab().index(CardId::new(80)) as i32,
        "the owner sees which card is being fused"
    );
    assert_eq!(
        field(&theirs, "pending", "present"),
        0.0,
        "the opponent sees nothing pending"
    );
    assert_eq!(their_cards[19], 0, "the opponent does not see the card");

    // 素材の候補も相手には見えない。手札の素材を別のカードに変えても、相手の数値化は変わらない。
    game.players[0].hand[1] = ReserveCard::new(test_id(901), CardId::new(82));
    let (mine_after, _) = encode(&game, Seat::First);
    let (theirs_after, their_cards_after) = encode(&game, Seat::Second);
    assert_ne!(mine, mine_after, "the owner sees the material in the hand");
    assert_eq!(
        theirs, theirs_after,
        "the opponent does not see the material candidate"
    );
    assert_eq!(their_cards, their_cards_after);
}

/// 融合の素材を選んでいる間、相手の視点で数値化した全体の区画は、選択に入る前の同じ盤面を相手の視点で数値化したものと等しい [rule:fusion.target-while-choosing]。
#[test]
fn a_pending_fusion_choice_is_the_main_phase_for_the_opponent() {
    let mut db = test_db();
    db.insert(CardDef {
        id: CardId::new(80),
        name: "fusing follower".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(Trigger::Fused, Effect::Seq(vec![])).choose(
            ChoiceFilter::FusionMaterial(FusionFilter::Kind {
                kind: None,
                class: None,
                tribe: Tribes::NONE,
            }),
            8,
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(81),
        name: "material".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        ..Default::default()
    });
    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let deck = make_deck(10);
    let mut game = Game::new(&db, [deck.clone(), deck], 5).unwrap();
    game.phase = Phase::Main(Seat::First);
    game.turn = 1;
    game.players[0].pp = 1;
    game.players[0].max_pp = 1;
    game.players[0]
        .hand
        .push(ReserveCard::new(test_id(900), CardId::new(80)));
    game.players[0]
        .hand
        .push(ReserveCard::new(test_id(901), CardId::new(81)));
    let hand = game.players[0].hand.len() - 2;

    let before = segment_values(&enc, spec, &db, &game, Seat::Second, "global");
    game.step(&db, cardsim_core::Action::Fuse { hand }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    let after = segment_values(&enc, spec, &db, &game, Seat::Second, "global");
    assert_eq!(
        before, after,
        "the opponent sees the main phase, not the choice"
    );

    // 選ぶプレイヤーには選択中であることと選択の種類を出す。
    assert_eq!(
        segment_field(
            &enc,
            spec,
            &db,
            &game,
            Seat::First,
            "global",
            "phase_choosing"
        ),
        1.0
    );
    assert_eq!(
        segment_field(
            &enc,
            spec,
            &db,
            &game,
            Seat::First,
            "global",
            "choosing_ally_hand"
        ),
        1.0
    );
}

/// 選んでいる途中の盤面で、相手の席の数値化は宣言の直前の盤面のものとビット単位で等しい [rule:choose.pending-hidden] [rule:fusion.target-while-choosing]。
#[test]
fn the_opponents_encoding_during_every_choice_equals_the_board_before_the_declaration() {
    let mut db = test_db();
    db.insert(CardDef {
        id: CardId::new(90),
        name: "evolve chooser".to_string(),
        kind: CardKind::Follower,
        cost: 2,
        atk: 2,
        life: 2,
        abilities: vec![
            Ability::new(Trigger::Evolve, Effect::Seq(Vec::new()))
                .choose(ChoiceFilter::AllyHandFollower, 1),
        ],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(91),
        name: "engage chooser".to_string(),
        kind: CardKind::Amulet,
        cost: 1,
        abilities: vec![
            Ability::new(Trigger::Engage(1), Effect::Seq(Vec::new()))
                .choose(ChoiceFilter::AllyHandFollower, 1),
        ],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(92),
        name: "fuse chooser".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![
            Ability::new(Trigger::Fused, Effect::Seq(Vec::new())).choose(
                ChoiceFilter::FusionMaterial(FusionFilter::Kind {
                    kind: None,
                    class: None,
                    tribe: Tribes::NONE,
                }),
                8,
            ),
        ],
        ..Default::default()
    });
    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let encode = |game: &Game| {
        let mut floats = vec![0.0f32; spec.float_len];
        let mut cards = vec![0i32; spec.card_slots];
        enc.encode_into(&db, game, Seat::Second, &mut floats, &mut cards);
        (
            floats.into_iter().map(f32::to_bits).collect::<Vec<_>>(),
            cards,
        )
    };
    let check = |before: &Game, after: &Game| {
        assert!(matches!(after.phase, Phase::Choosing(Seat::First)));
        assert_eq!(encode(before), encode(after));
    };
    let setup = |hand: &[u32], board: Vec<Unit>, enemy: Vec<Unit>| {
        let deck = make_deck(30);
        let mut game = Game::new(&db, [deck.clone(), deck], 7).unwrap();
        game.phase = Phase::Main(Seat::First);
        game.turn = 5;
        let first = &mut game.players[Seat::First.index()];
        first.max_pp = 10;
        first.pp = 10;
        first.ep = 2;
        first.sep = 2;
        first.turns_taken = 5;
        first.hand = hand
            .iter()
            .enumerate()
            .map(|(i, &card)| ReserveCard::new(test_id(900 + i as u32), CardId::new(card)))
            .collect();
        first.board = board;
        game.players[Seat::Second.index()].board = enemy;
        game
    };
    // プレイ（手札を選ぶ枠）。
    {
        let mut game = setup(&[50, 20], Vec::new(), Vec::new());
        let before = game.clone();
        game.step(&db, Action::Play { hand: 0 }).expect("play");
        check(&before, &game);
    }
    // プレイ（場を選ぶ枠）。
    {
        let mut game = setup(
            &[30, 20],
            Vec::new(),
            vec![test_unit(300, 10, CardKind::Follower, 1, 1)],
        );
        let before = game.clone();
        game.step(&db, Action::Play { hand: 0 }).expect("play");
        check(&before, &game);
    }
    // 進化。
    {
        let mut game = setup(
            &[20],
            vec![test_unit(200, 90, CardKind::Follower, 2, 2)],
            Vec::new(),
        );
        let before = game.clone();
        game.step(&db, Action::Evolve { unit: 0 }).expect("evolve");
        check(&before, &game);
    }
    // アクト。
    {
        let mut game = setup(
            &[20],
            vec![test_unit(201, 91, CardKind::Amulet, 0, 0)],
            Vec::new(),
        );
        let before = game.clone();
        game.step(&db, Action::Engage { unit: 0 }).expect("engage");
        check(&before, &game);
    }
    // 融合。
    {
        let mut game = setup(&[92, 20], Vec::new(), Vec::new());
        let before = game.clone();
        game.step(&db, Action::Fuse { hand: 0 }).expect("fuse");
        check(&before, &game);
    }
}

/// 【モード】を選んでいる間、相手の視点で数値化した全体の区画は、選択に入る前の同じ盤面を相手の視点で数値化したものと等しい [rule:choose.pending-hidden]。
#[test]
fn a_pending_mode_choice_is_the_main_phase_for_the_opponent() {
    let mut db = test_db();
    db.insert(CardDef {
        id: CardId::new(70),
        name: "mode spell".to_string(),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![
            Ability::new(
                Trigger::Spell,
                Effect::Modes(vec![
                    Effect::Draw(1.into()),
                    Effect::Damage(EffectTarget::EnemyLeader, 1.into()),
                ]),
            )
            .choose(ChoiceFilter::Mode(2), 1),
        ],
        ..Default::default()
    });
    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let deck = make_deck(10);
    let mut game = Game::new(&db, [deck.clone(), deck], 3).unwrap();
    game.phase = Phase::Main(Seat::First);
    game.turn = 1;
    game.players[0].pp = 1;
    game.players[0].max_pp = 1;
    game.players[0]
        .hand
        .push(ReserveCard::new(test_id(900), CardId::new(70)));
    let hand = game.players[0].hand.len() - 1;

    let before = segment_values(&enc, spec, &db, &game, Seat::Second, "global");
    game.step(&db, cardsim_core::Action::Play { hand }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    let after = segment_values(&enc, spec, &db, &game, Seat::Second, "global");
    assert_eq!(
        before, after,
        "the opponent sees the main phase, not the choice"
    );

    // 選ぶプレイヤーには選択中であることと選択の種類を出す。
    assert_eq!(
        segment_field(
            &enc,
            spec,
            &db,
            &game,
            Seat::First,
            "global",
            "phase_choosing"
        ),
        1.0
    );
    assert_eq!(
        segment_field(
            &enc,
            spec,
            &db,
            &game,
            Seat::First,
            "global",
            "choosing_mode"
        ),
        1.0
    );
}

// 「ターン終了まで」の部分と、手札の生の負のコスト。相手の手札は枚数しか出さない。
#[test]
fn temporary_parts_and_the_raw_cost_of_a_hand_card() {
    let db = test_db();
    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let deck = make_deck(10);
    let mut game = Game::new(&db, [deck.clone(), deck], 1).unwrap();
    game.phase = Phase::Main(Seat::First);

    let p1 = &mut game.players[Seat::First.index()];
    p1.turns_taken = 3;
    let mut cheap = ReserveCard::new(test_id(100), CardId::new(20));
    cheap.state_mut().cost = cardsim_core::Timed::settled(-4); // コスト2から4を引くと `-2`。表示は0。
    cheap.state_mut().evolutions_seen = 3;
    p1.hand = vec![cheap];
    let mut atk_parts = Timed::settled(1);
    atk_parts.grant(Seat::First, 2, 0);
    let mut keyword_parts = Timed::settled(Keywords::NONE);
    keyword_parts.grant(Seat::First, Keywords::WARD, Keywords::NONE);
    p1.board.push(Unit {
        id: test_id(200),
        card: CardId::new(10),
        kind: CardKind::Follower,
        atk: 3,
        life: 1,
        max_life: 1,
        keywords: Keywords::WARD,
        atk_parts,
        keyword_parts,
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
        granted: Vec::new(),
        held: Held::ALL,
        hand_granted: 0,
        fused_public: false,
        copy_source: cardsim_core::InstanceId::NONE,
        board_loss: cardsim_core::BoardLoss::None,
        tribes: cardsim_core::Tribes::NONE,
        seq_step: 0,
    });
    let mut changed = ReserveCard::new(test_id(300), CardId::new(40));
    changed.state_mut().cost.grant(Seat::First, -3, 0);
    changed.state_mut().evolutions_seen = 4;
    game.players[Seat::Second.index()].hand =
        vec![ReserveCard::new(test_id(301), CardId::new(10)), changed];

    let encode = |game: &Game| {
        let mut floats = vec![0.0f32; spec.float_len];
        let mut cards = vec![0i32; spec.card_slots];
        enc.encode_into(&db, game, Seat::First, &mut floats, &mut cards);
        floats
    };
    let floats = encode(&game);
    let field = |floats: &[f32], seg: &str, elem: usize, name: &str| {
        let s = spec.segments.iter().find(|s| s.name == seg).unwrap();
        floats[s.offset + elem * s.fields.len() + s.fields.iter().position(|f| f == name).unwrap()]
    };
    assert!((field(&floats, "my_board", 0, "atk_until_own_turn_end") - 0.2).abs() < 1e-6);
    assert_eq!(
        field(&floats, "my_board", 0, "atk_until_opponent_turn_end"),
        0.0
    );
    assert_eq!(
        field(&floats, "my_board", 0, "kw_until_own_turn_end_ward"),
        1.0
    );
    assert_eq!(
        field(&floats, "my_board", 0, "kw_until_own_turn_end_rush"),
        0.0
    );
    assert_eq!(
        field(&floats, "my_board", 0, "kw_until_opponent_turn_end_ward"),
        0.0
    );
    assert_eq!(field(&floats, "my_hand", 0, "cost"), 0.0);
    assert!((field(&floats, "my_hand", 0, "raw_cost") + 0.2).abs() < 1e-6);
    assert!((field(&floats, "my_hand", 0, "gauge") - 6.0 / 15.0).abs() < 1e-6);
    // 相手の手札は枚数だけ。枠ごとの隠れた状態は出さない。
    let opp = spec.segments.iter().find(|s| s.name == "opp").unwrap();
    let hand_idx = opp.fields.iter().position(|f| f == "hand").unwrap();
    assert!((floats[opp.offset + hand_idx] - 2.0 / 9.0).abs() < 1e-6);

    // コスト変更を保って相手の非公開カードのIDを変えても観測は一致する。
    let mut swapped = game.clone();
    for h in &mut swapped.players[Seat::Second.index()].hand {
        *h = ReserveCard::with_state(h.id, CardId::new(60), std::mem::take(h.state_mut()));
    }
    assert_eq!(floats, encode(&swapped));
}

/// 同じ個体でも観測者を替えると、自分と相手の期限つきの特徴が入れ替わる。
/// 空の箱にも欄があり、値は0になる。
#[test]
fn timed_parts_swap_with_the_viewer_and_always_have_their_fields() {
    let db = test_db();
    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let deck = make_deck(10);
    let mut game = Game::new(&db, [deck.clone(), deck], 1).unwrap();
    game.phase = Phase::Main(Seat::First);

    let mut unit = test_unit(200, 10, CardKind::Follower, 3, 1);
    unit.atk_parts.grant(Seat::Second, 2, 0);
    unit.atk = 5;
    unit.keyword_parts
        .grant(Seat::Second, Keywords::WARD, Keywords::NONE);
    unit.keywords = Keywords::WARD;
    game.players[Seat::First.index()].board.push(unit);
    for seat in [Seat::First, Seat::Second] {
        let mut hand = ReserveCard::new(test_id(300 + seat.index() as u32), CardId::new(20));
        hand.state_mut().cost.grant(Seat::First, -3, 0);
        game.players[seat.index()].hand = vec![hand];
        game.players[seat.index()].leader_marks.grant(
            Seat::First,
            LeaderMarks::DAMAGE_CAP_0,
            LeaderMarks::NONE,
        );
    }

    let board_seg = spec.segments.iter().find(|s| s.name == "my_board").unwrap();
    for name in [
        "atk_until_own_turn_end",
        "atk_until_opponent_turn_end",
        "kw_until_own_turn_end_ward",
        "kw_until_opponent_turn_end_ward",
        "kw_until_own_turn_end_choice_lock",
        "kw_until_opponent_turn_end_choice_lock",
    ] {
        assert!(
            board_seg.fields.iter().any(|f| f == name),
            "my_board has {name}"
        );
    }

    // 先攻から見ると、後攻の箱は相手のターン終了時に切れる分。
    let own = |game: &Game, viewer, segment, name| {
        segment_field(&enc, spec, &db, game, viewer, segment, name)
    };
    assert_eq!(
        own(&game, Seat::First, "my_board", "atk_until_own_turn_end"),
        0.0
    );
    assert!(
        (own(
            &game,
            Seat::First,
            "my_board",
            "atk_until_opponent_turn_end"
        ) - 0.2)
            .abs()
            < 1e-6
    );
    assert_eq!(
        own(&game, Seat::First, "my_board", "kw_until_own_turn_end_ward"),
        0.0
    );
    assert_eq!(
        own(
            &game,
            Seat::First,
            "my_board",
            "kw_until_opponent_turn_end_ward"
        ),
        1.0
    );
    assert_eq!(
        own(&game, Seat::First, "my_board", "kw_until_own_turn_end_rush"),
        0.0
    );
    // 空の枠も同じ欄に0を出す。
    let empty = |game: &Game, name| {
        let values = segment_values(&enc, spec, &db, game, Seat::First, "my_board");
        let s = spec.segments.iter().find(|s| s.name == "my_board").unwrap();
        values[s.fields.len() + s.fields.iter().position(|f| f == name).unwrap()]
    };
    assert_eq!(empty(&game, "atk_until_own_turn_end"), 0.0);
    assert_eq!(empty(&game, "atk_until_opponent_turn_end"), 0.0);
    assert_eq!(empty(&game, "kw_until_own_turn_end_ward"), 0.0);
    assert_eq!(empty(&game, "kw_until_opponent_turn_end_ward"), 0.0);

    // 手札のコスト変更も、観測者から見た自分と相手それぞれのターン終了時に切れる分に分ける。
    let hand_seg = spec.segments.iter().find(|s| s.name == "my_hand").unwrap();
    for name in ["cost_until_own_turn_end", "cost_until_opponent_turn_end"] {
        assert!(
            hand_seg.fields.iter().any(|f| f == name),
            "my_hand has {name}"
        );
    }
    let hand_field =
        |game: &Game, viewer, name| segment_field(&enc, spec, &db, game, viewer, "my_hand", name);
    assert!((hand_field(&game, Seat::First, "cost_until_own_turn_end") + 0.3).abs() < 1e-6);
    assert_eq!(
        hand_field(&game, Seat::First, "cost_until_opponent_turn_end"),
        0.0
    );
    assert_eq!(
        hand_field(&game, Seat::Second, "cost_until_own_turn_end"),
        0.0
    );
    assert!((hand_field(&game, Seat::Second, "cost_until_opponent_turn_end") + 0.3).abs() < 1e-6);
    let empty_hand = |name| {
        let values = segment_values(&enc, spec, &db, &game, Seat::First, "my_hand");
        values[hand_seg.fields.len() + hand_seg.fields.iter().position(|f| f == name).unwrap()]
    };
    assert_eq!(empty_hand("cost_until_own_turn_end"), 0.0);
    assert_eq!(empty_hand("cost_until_opponent_turn_end"), 0.0);

    // 後攻から見ると、相手の場の個体でも後攻の箱は自分のターン終了時に切れる分。
    assert!((own(&game, Seat::Second, "opp_board", "atk_until_own_turn_end") - 0.2).abs() < 1e-6);
    assert_eq!(
        own(
            &game,
            Seat::Second,
            "opp_board",
            "atk_until_opponent_turn_end"
        ),
        0.0
    );
    assert_eq!(
        own(
            &game,
            Seat::Second,
            "opp_board",
            "kw_until_own_turn_end_ward"
        ),
        1.0
    );
    assert_eq!(
        own(
            &game,
            Seat::Second,
            "opp_board",
            "kw_until_opponent_turn_end_ward"
        ),
        0.0
    );

    // 観測者を替えると、リーダーのダメージ無効が切れるターンの特徴も入れ替わる。
    for segment in ["me", "opp"] {
        let seg = spec.segments.iter().find(|s| s.name == segment).unwrap();
        for name in [
            "leader_damage_cap_0",
            "leader_damage_cap_0_until_own_turn_end",
            "leader_damage_cap_0_until_opponent_turn_end",
        ] {
            assert!(seg.fields.iter().any(|f| f == name), "{segment} has {name}");
        }
    }
    assert_eq!(own(&game, Seat::First, "me", "leader_damage_cap_0"), 1.0);
    assert_eq!(
        own(
            &game,
            Seat::First,
            "me",
            "leader_damage_cap_0_until_own_turn_end"
        ),
        1.0
    );
    assert_eq!(
        own(
            &game,
            Seat::First,
            "me",
            "leader_damage_cap_0_until_opponent_turn_end"
        ),
        0.0
    );
    assert_eq!(
        own(
            &game,
            Seat::Second,
            "me",
            "leader_damage_cap_0_until_own_turn_end"
        ),
        0.0
    );
    assert_eq!(
        own(
            &game,
            Seat::Second,
            "me",
            "leader_damage_cap_0_until_opponent_turn_end"
        ),
        1.0
    );
    assert_eq!(own(&game, Seat::First, "opp", "leader_damage_cap_0"), 1.0);
    assert_eq!(
        own(
            &game,
            Seat::First,
            "opp",
            "leader_damage_cap_0_until_own_turn_end"
        ),
        1.0
    );
    assert_eq!(
        own(
            &game,
            Seat::Second,
            "opp",
            "leader_damage_cap_0_until_opponent_turn_end"
        ),
        1.0
    );

    // 永続の指定で箱を空にしても、現在の攻撃力は5のまま。
    game.players[Seat::First.index()].board[0]
        .atk_parts
        .set(0, 5);
    game.players[Seat::First.index()].board[0].atk = 5;
    assert_eq!(own(&game, Seat::First, "my_board", "atk"), 0.5);
    assert_eq!(
        own(
            &game,
            Seat::First,
            "my_board",
            "atk_until_opponent_turn_end"
        ),
        0.0
    );
}

/// 初期盤面ではリーダーのダメージ無効とデッキの下のカードの特徴は0。
#[test]
fn the_initial_board_has_no_leader_damage_nullification() {
    let db = test_db();
    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let deck = make_deck(10);
    let game = Game::new(&db, [deck.clone(), deck], 1).unwrap();
    let names = [
        "leader_damage_cap_0",
        "leader_damage_cap_0_until_own_turn_end",
        "leader_damage_cap_0_until_opponent_turn_end",
        "leader_damage_taken_bonus",
        "leader_barrier",
        "deck_bottom_victory",
    ];
    for segment in ["me", "opp"] {
        let seg = spec.segments.iter().find(|s| s.name == segment).unwrap();
        for name in names {
            assert!(seg.fields.iter().any(|f| f == name), "{segment} has {name}");
            for viewer in [Seat::First, Seat::Second] {
                assert_eq!(
                    segment_field(&enc, spec, &db, &game, viewer, segment, name),
                    0.0,
                    "{segment} {name} for {viewer:?}"
                );
            }
        }
    }
    let mut changed = game.clone();
    changed.players[Seat::First.index()].deck_bottom = DeckBottom::Victory;
    assert_eq!(
        segment_field(
            &enc,
            spec,
            &db,
            &changed,
            Seat::First,
            "me",
            "deck_bottom_victory"
        ),
        1.0
    );
    assert_eq!(
        segment_field(
            &enc,
            spec,
            &db,
            &changed,
            Seat::Second,
            "opp",
            "deck_bottom_victory"
        ),
        1.0
    );
    assert_eq!(
        segment_field(
            &enc,
            spec,
            &db,
            &changed,
            Seat::First,
            "opp",
            "deck_bottom_victory"
        ),
        0.0
    );
}

#[test]
fn test_enemy_follower_or_leader_features_and_choosing() {
    let mut db = test_db();
    db.insert(CardDef {
        id: CardId::new(80),
        name: "golden sword".to_string(),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![
            Ability::new(
                Trigger::Spell,
                Effect::Damage(EffectTarget::Chosen(0), 1.into()),
            )
            .choose(ChoiceFilter::EnemyFollowerOrLeader, 1),
        ],
        ..Default::default()
    });
    let enc = Encoder::new(&db);
    let spec = enc.spec();

    let hand_seg = spec.segments.iter().find(|s| s.name == "my_hand").unwrap();
    let card_feat_offset_in_hand = hand_seg.fields.len() - CARD_FEATS;
    let card_field_names = &hand_seg.fields[card_feat_offset_in_hand..];
    let idx_of = |name: &str| -> usize {
        card_field_names
            .iter()
            .position(|f| f == name)
            .unwrap_or_else(|| panic!("missing card feature {name}"))
    };
    let f80 = enc.card_features(CardId::new(80));
    assert_eq!(f80[idx_of("card_choice_enemy_follower")], 1.0);
    assert_eq!(f80[idx_of("card_choose_leader")], 1.0);

    let deck = make_deck(30);
    let mut game = Game::new(&db, [deck.clone(), deck], 5).unwrap();
    game.step(&db, cardsim_core::Action::Mulligan { swap: 0 })
        .unwrap();
    game.step(&db, cardsim_core::Action::Mulligan { swap: 0 })
        .unwrap();
    let me = &mut game.players[0];
    me.pp = 1;
    me.max_pp = 1;
    me.hand
        .push(ReserveCard::new(test_id(950), CardId::new(80)));
    let hand = me.hand.len() - 1;
    game.step(&db, cardsim_core::Action::Play { hand }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));

    let mut floats = vec![0.0f32; spec.float_len];
    let mut cards = vec![0i32; spec.card_slots];
    enc.encode_into(&db, &game, Seat::First, &mut floats, &mut cards);

    let field = |seg: &str, name: &str| {
        let s = spec.segments.iter().find(|s| s.name == seg).unwrap();
        floats[s.offset + s.fields.iter().position(|f| f == name).unwrap()]
    };
    assert_eq!(field("global", "choosing_enemy_follower_or_leader"), 1.0);
    assert_eq!(field("global", "choosing_enemy_follower"), 0.0);
    assert!((field("global", "choosing_remaining") - 1.0 / 3.0).abs() < 1e-6);
}

// `my_hand` の `atk_mod`・`life_mod` は手札とデッキで受けた変更を合算する。
#[test]
fn test_my_hand_stats_are_the_sum_of_hand_and_deck_changes() {
    let db = test_db();
    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let deck = make_deck(10);
    let mut game = Game::new(&db, [deck.clone(), deck], 1).unwrap();
    game.phase = Phase::Main(Seat::First);

    let mut card = ReserveCard::new(test_id(100), CardId::new(20));
    card.state_mut().atk_mod = 1;
    card.state_mut().life_mod = -2;
    card.state_mut().deck_atk_mod = 2;
    card.state_mut().deck_life_mod = 3;
    game.players[Seat::First.index()].hand = vec![card];

    let mut floats = vec![0.0f32; spec.float_len];
    let mut cards = vec![0i32; spec.card_slots];
    enc.encode_into(&db, &game, Seat::First, &mut floats, &mut cards);
    let field = |name: &str| {
        let s = spec.segments.iter().find(|s| s.name == "my_hand").unwrap();
        floats[s.offset + s.fields.iter().position(|f| f == name).unwrap()]
    };
    assert!((field("atk_mod") - 0.3).abs() < 1e-6, "1 + 2");
    assert!((field("life_mod") - 0.1).abs() < 1e-6, "-2 + 3");
}

// 【信仰】：席ごとの5枠に値と得た能力の数を出し、両方の席から同じ値が見える。
#[test]
fn faith_slots_are_public_and_follow_the_order_of_the_player() {
    let db = test_db();
    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let deck = make_deck(30);
    let mut game = Game::new(&db, [deck.clone(), deck], 1).unwrap();
    game.phase = Phase::Main(Seat::First);

    // `source` は信仰を持たないカードでもよい（`LeaderArea::faiths` をそのまま読む）。
    game.players[Seat::First.index()].leader_area.faiths = vec![
        Faith {
            source: CardId::new(10),
            value: 4,
            granted: Vec::new(),
        },
        Faith {
            source: CardId::new(20),
            value: 2,
            granted: vec![
                Gained::Text(CardId::new(40), 0),
                Gained::Text(CardId::new(40), 1),
                Gained::Text(CardId::new(40), 2),
            ],
        },
    ];
    game.players[Seat::Second.index()].leader_area.faiths = vec![Faith {
        source: CardId::new(30),
        value: 7,
        granted: vec![Gained::Text(CardId::new(40), 0)],
    }];

    let encode = |viewer: Seat| {
        let mut floats = vec![0.0f32; spec.float_len];
        let mut cards = vec![0i32; spec.card_slots];
        enc.encode_into(&db, &game, viewer, &mut floats, &mut cards);
        (floats, cards)
    };
    let faiths = spec.segments.iter().find(|s| s.name == "faiths").unwrap();
    let field = |floats: &[f32], elem: usize, name: &str| {
        floats[faiths.offset
            + elem * faiths.fields.len()
            + faiths.fields.iter().position(|f| f == name).unwrap()]
    };
    let card_feats_in_slot = faiths.fields.len() - CARD_FEATS;

    let (first_floats, first_cards) = encode(Seat::First);
    assert_eq!(field(&first_floats, 0, "present"), 1.0);
    assert!((field(&first_floats, 0, "value") - 0.4).abs() < 1e-6);
    assert_eq!(field(&first_floats, 0, "granted"), 0.0);
    assert_eq!(field(&first_floats, 1, "present"), 1.0);
    assert!((field(&first_floats, 1, "value") - 0.2).abs() < 1e-6);
    assert!((field(&first_floats, 1, "granted") - 0.3).abs() < 1e-6);
    assert_eq!(field(&first_floats, 2, "present"), 0.0);
    // 相手の信仰は添え字5から。
    assert_eq!(field(&first_floats, 5, "present"), 1.0);
    assert!((field(&first_floats, 5, "value") - 0.7).abs() < 1e-6);
    assert!((field(&first_floats, 5, "granted") - 0.1).abs() < 1e-6);
    // カードの枠は `source` の語彙の添え字、特徴は `source` のもの。
    assert_eq!(first_cards[30], enc.vocab().index(CardId::new(10)) as i32);
    assert_eq!(first_cards[31], enc.vocab().index(CardId::new(20)) as i32);
    assert_eq!(first_cards[32], 0);
    assert_eq!(first_cards[35], enc.vocab().index(CardId::new(30)) as i32);
    let second_slot_start = faiths.offset + faiths.fields.len();
    assert_eq!(
        &first_floats
            [second_slot_start + card_feats_in_slot..second_slot_start + faiths.fields.len()],
        enc.card_features(CardId::new(20))
    );

    // 相手から見ると `my` と `opp` が入れ替わり、同じ値が入る。
    let (second_floats, second_cards) = encode(Seat::Second);
    assert_eq!(field(&second_floats, 0, "present"), 1.0);
    assert!((field(&second_floats, 0, "value") - 0.7).abs() < 1e-6);
    assert_eq!(field(&second_floats, 1, "present"), 0.0);
    assert_eq!(field(&second_floats, 5, "present"), 1.0);
    assert!((field(&second_floats, 5, "value") - 0.4).abs() < 1e-6);
    assert!((field(&second_floats, 6, "value") - 0.2).abs() < 1e-6);
    assert_eq!(second_cards[30], enc.vocab().index(CardId::new(30)) as i32);
    assert_eq!(second_cards[35], enc.vocab().index(CardId::new(10)) as i32);
}

// 信仰の無い盤面では、席ごとの5枠ともすべて0。
#[test]
fn a_player_without_faiths_fills_every_faith_slot_with_zero() {
    let db = test_db();
    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let faiths = spec.segments.iter().find(|s| s.name == "faiths").unwrap();
    assert_eq!(faiths.fields.len(), 3 + CARD_FEATS);
    assert_eq!(faiths.len, 2 * 5 * faiths.fields.len());

    let deck = make_deck(30);
    let game = Game::new(&db, [deck.clone(), deck], 1).unwrap();
    let mut floats = vec![0.0f32; spec.float_len];
    let mut cards = vec![0i32; spec.card_slots];
    enc.encode_into(&db, &game, Seat::First, &mut floats, &mut cards);
    assert_eq!(
        &floats[faiths.offset..faiths.offset + faiths.len],
        vec![0.0f32; faiths.len].as_slice()
    );
    assert_eq!(&cards[30..40], vec![0i32; 10].as_slice());
}

// 第10弾のロイヤルの、手札で働く【アクト】の誘発と、交換・新しい条件の特徴。
#[test]
fn test_set10_evidence_features_and_player_act_record() {
    const TYPED: u32 = 81;
    const PLAIN: u32 = 82;
    let mut db = test_db();
    db.insert(CardDef {
        id: CardId::new(TYPED),
        name: "typed hand swapper".to_string(),
        class: Class::Sword,
        kind: CardKind::Follower,
        cost: 2,
        atk: 2,
        life: 1,
        abilities: vec![
            Ability::new(
                Watch::on(Event::Engaged)
                    .by(Actor::Ally)
                    .at(Zone::HAND)
                    .kind(CardKind::Amulet)
                    .tribe(Tribes::CLUE),
                Effect::Seq(vec![
                    Effect::SwapStats(EffectTarget::This),
                    Effect::Buff(EffectTarget::This, 1, 0),
                ]),
            ),
            Ability::new(
                Trigger::Fanfare,
                Effect::If(Cond::ThisAtkLessThanLife, Box::new(Effect::Seq(vec![]))),
            ),
            Ability::new(
                Trigger::Fanfare,
                Effect::If(Cond::ThisAtkGreaterThanLife, Box::new(Effect::Seq(vec![]))),
            ),
            Ability::new(
                Trigger::Fanfare,
                Effect::If(
                    Cond::ActedAmuletThisTurn(Tribes::CLUE),
                    Box::new(Effect::Seq(vec![])),
                ),
            ),
        ],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(PLAIN),
        name: "plain hand cost".to_string(),
        class: Class::Sword,
        kind: CardKind::Follower,
        cost: 2,
        atk: 2,
        life: 1,
        abilities: vec![
            Ability::new(
                Watch::on(Event::Engaged)
                    .by(Actor::Ally)
                    .at(Zone::HAND)
                    .kind(CardKind::Amulet)
                    .tribe(Tribes::NONE),
                Effect::ModifyCost(EffectTarget::This, -1),
            ),
            Ability::new(
                Trigger::Fanfare,
                Effect::If(
                    Cond::ActedAmuletThisTurn(Tribes::NONE),
                    Box::new(Effect::Seq(vec![])),
                ),
            ),
        ],
        ..Default::default()
    });
    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let hand_seg = spec
        .segments
        .iter()
        .find(|s| s.name == "my_hand")
        .expect("my_hand segment");
    let card_field_names = &hand_seg.fields[hand_seg.fields.len() - CARD_FEATS..];
    let idx_of = |name: &str| -> usize {
        card_field_names
            .iter()
            .position(|f| f == name)
            .unwrap_or_else(|| panic!("missing card feature {name}"))
    };

    let feats = enc.card_features(CardId::new(TYPED));
    assert_eq!(feats[idx_of("card_watch_event_engaged")], 1.0);
    assert_eq!(feats[idx_of("card_watch_actor_ally")], 1.0);
    assert_eq!(feats[idx_of("card_watch_zone_hand")], 1.0);
    assert_eq!(feats[idx_of("card_watch_subject_kind_amulet")], 1.0);
    assert_eq!(feats[idx_of("card_watch_filter_tribe_21")], 1.0);
    assert_eq!(feats[idx_of("card_swap_stats")], 1.0);
    assert_eq!(feats[idx_of("card_cond_this_atk_less_than_life")], 1.0);
    assert_eq!(feats[idx_of("card_cond_this_atk_greater_than_life")], 1.0);
    assert_eq!(feats[idx_of("card_cond_acted_amulet_this_turn")], 1.0);
    assert_eq!(feats[idx_of("card_cond_acted_clue_this_turn")], 1.0);

    // 絞らない【アクト】の誘発と条件には、証拠で絞る特徴も交換も付かない。
    let plain = enc.card_features(CardId::new(PLAIN));
    assert_eq!(plain[idx_of("card_watch_event_engaged")], 1.0);
    assert_eq!(plain[idx_of("card_watch_actor_ally")], 1.0);
    assert_eq!(plain[idx_of("card_watch_zone_hand")], 1.0);
    assert_eq!(plain[idx_of("card_watch_subject_kind_amulet")], 1.0);
    assert_eq!(plain[idx_of("card_watch_filter_tribe_21")], 0.0);
    assert_eq!(plain[idx_of("card_swap_stats")], 0.0);
    assert_eq!(plain[idx_of("card_cond_acted_amulet_this_turn")], 1.0);
    assert_eq!(plain[idx_of("card_cond_acted_clue_this_turn")], 0.0);

    // このターンに【アクト】したアミュレットの記録は、プレイヤーの公開の特徴に出る。
    let deck = make_deck(30);
    let mut game = Game::new(&db, [deck.clone(), deck], 1).unwrap();
    game.phase = Phase::Main(Seat::First);
    game.players[Seat::First.index()]
        .tally
        .engaged_amulets_this_turn = Some(Tribes::CLUE);
    let mut floats = vec![0.0f32; spec.float_len];
    let mut cards = vec![0i32; spec.card_slots];
    enc.encode_into(&db, &game, Seat::First, &mut floats, &mut cards);
    let me = spec.segments.iter().find(|s| s.name == "me").unwrap();
    let field = |name: &str| -> usize {
        me.fields
            .iter()
            .position(|f| f == name)
            .unwrap_or_else(|| panic!("missing player field {name}"))
    };
    assert_eq!(floats[me.offset + field("engaged_amulet_this_turn")], 1.0);
    assert_eq!(floats[me.offset + field("engaged_clue_this_turn")], 1.0);

    // アクトしていないゲームでは0になる。
    game.players[Seat::First.index()]
        .tally
        .engaged_amulets_this_turn = None;
    enc.encode_into(&db, &game, Seat::First, &mut floats, &mut cards);
    assert_eq!(floats[me.offset + field("engaged_amulet_this_turn")], 0.0);
    assert_eq!(floats[me.offset + field("engaged_clue_this_turn")], 0.0);
}

// 第10弾の、タイプで絞ったアミュレットの消滅と、タイプで絞ったランダムな味方フォロワー。
#[test]
fn test_set10_tribe_target_features() {
    const EVIDENCE_ONLY: u32 = 90;
    const ALL_AMULETS: u32 = 91;
    const DEPARTED_RANDOM: u32 = 92;
    const PLAIN_RANDOM: u32 = 93;
    const TRIBE_GRANT: u32 = 94;
    const PLAIN_GRANT: u32 = 95;
    let mut db = test_db();
    let spell = |id: u32, effect: Effect| CardDef {
        id: CardId::new(id),
        name: format!("tribe target spell {id}"),
        class: Class::Haven,
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![Ability::new(Trigger::Spell, effect)],
        ..Default::default()
    };
    db.insert(spell(
        EVIDENCE_ONLY,
        Effect::Banish(EffectTarget::AllyAmuletsOfTribe(Tribes::CLUE)),
    ));
    db.insert(spell(ALL_AMULETS, Effect::Banish(EffectTarget::AllAmulets)));
    for (id, target) in [
        (
            DEPARTED_RANDOM,
            EffectTarget::RandomAllyWhere(
                cardsim_core::AllyFilter {
                    tribe: Tribes::DEPARTED,
                    ..Default::default()
                },
                1,
            ),
        ),
        (PLAIN_RANDOM, EffectTarget::RandomAllyFollowers(1)),
    ] {
        db.insert(CardDef {
            id: CardId::new(id),
            name: format!("tribe target follower {id}"),
            class: Class::Abyss,
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities: vec![Ability::new(Trigger::Fanfare, Effect::Remember(target))],
            ..Default::default()
        });
    }
    // 絞った対象は、どの効果からでも同じ特徴になる（`Grant` でも区別する）。
    for (id, target) in [
        (
            TRIBE_GRANT,
            EffectTarget::RandomAllyWhere(
                cardsim_core::AllyFilter {
                    tribe: Tribes::DEPARTED,
                    ..Default::default()
                },
                1,
            ),
        ),
        (PLAIN_GRANT, EffectTarget::RandomAllyFollowers(1)),
    ] {
        db.insert(CardDef {
            id: CardId::new(id),
            name: format!("tribe target granter {id}"),
            class: Class::Haven,
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities: vec![Ability::new(
                Trigger::Fanfare,
                Effect::Grant(target, Keywords::WARD.into()),
            )],
            ..Default::default()
        });
    }
    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let hand_seg = spec
        .segments
        .iter()
        .find(|s| s.name == "my_hand")
        .expect("my_hand segment");
    let card_field_names = &hand_seg.fields[hand_seg.fields.len() - CARD_FEATS..];
    let idx_of = |name: &str| -> usize {
        card_field_names
            .iter()
            .position(|f| f == name)
            .unwrap_or_else(|| panic!("missing card feature {name}"))
    };

    // 証拠・アミュレットだけの消滅と、アミュレットすべての消滅は別の特徴になる。
    let evidence = enc.card_features(CardId::new(EVIDENCE_ONLY));
    let all = enc.card_features(CardId::new(ALL_AMULETS));
    assert_eq!(evidence[idx_of("card_target_amulets_of_tribe")], 1.0);
    assert_eq!(evidence[idx_of("card_target_amulets")], 0.0);
    assert_eq!(all[idx_of("card_target_amulets_of_tribe")], 0.0);
    assert_eq!(all[idx_of("card_target_amulets")], 1.0);
    assert_ne!(evidence, all, "the two banishes are different");

    // 死者のフォロワーに絞ったランダムと、絞らないランダムも別の特徴になる。
    let departed = enc.card_features(CardId::new(DEPARTED_RANDOM));
    let plain = enc.card_features(CardId::new(PLAIN_RANDOM));
    assert_eq!(departed[idx_of("card_random_ally_of_tribe")], 1.0);
    assert_eq!(plain[idx_of("card_random_ally_of_tribe")], 0.0);
    assert_ne!(departed, plain, "the two random picks are different");

    // `Grant` の対象でも、タイプで絞ったランダムは同じ特徴になる。
    let granted = enc.card_features(CardId::new(TRIBE_GRANT));
    let plain_granted = enc.card_features(CardId::new(PLAIN_GRANT));
    assert_eq!(granted[idx_of("card_random_ally_of_tribe")], 1.0);
    assert_eq!(plain_granted[idx_of("card_random_ally_of_tribe")], 0.0);
    assert_ne!(
        granted, plain_granted,
        "another effect over the same target is different"
    );
}

// 第10弾で足した消滅の誘発と効果の特徴が、似た型と区別できる。
#[test]
fn test_set10_banish_features_are_distinct() {
    const SELF_BANISH: u32 = 96;
    const ALLY_BANISH: u32 = 97;
    const ENEMY_BANISH: u32 = 98;
    const CHEAPEST: u32 = 99;
    const PLAIN_BANISH: u32 = 100;
    const COPY_BANISHED: u32 = 101;
    const PLAIN_SUMMON: u32 = 102;
    let mut db = test_db();
    let follower = |id: u32, trigger: Trigger, effect: Effect| CardDef {
        id: CardId::new(id),
        name: format!("banish feature follower {id}"),
        class: Class::Abyss,
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(trigger, effect)],
        ..Default::default()
    };
    db.insert(follower(
        SELF_BANISH,
        Watch::on(Event::Banished).into(),
        Effect::Seq(Vec::new()),
    ));
    db.insert(follower(
        ALLY_BANISH,
        Watch::on(Event::Banished)
            .by(Actor::OtherAlly)
            .kinds(SubjectKind::FollowerOrAmulet)
            .into(),
        Effect::Seq(Vec::new()),
    ));
    db.insert(follower(
        ENEMY_BANISH,
        Watch::on(Event::Banished)
            .by(Actor::Enemy)
            .kind(CardKind::Follower)
            .into(),
        Effect::Seq(Vec::new()),
    ));
    db.insert(follower(
        COPY_BANISHED,
        Trigger::Fanfare,
        Effect::CopyBanishedToBoard,
    ));
    db.insert(follower(
        PLAIN_SUMMON,
        Trigger::Fanfare,
        Effect::Summon(CardId::new(1), Value::Const(1)),
    ));
    let spell = |id: u32, effect: Effect| CardDef {
        id: CardId::new(id),
        name: format!("banish feature spell {id}"),
        class: Class::Abyss,
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![Ability::new(Trigger::Spell, effect)],
        ..Default::default()
    };
    db.insert(spell(CHEAPEST, Effect::BanishCheapestHandCard));
    db.insert(spell(
        PLAIN_BANISH,
        Effect::Banish(EffectTarget::EnemyFollowers),
    ));

    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let hand_seg = spec
        .segments
        .iter()
        .find(|s| s.name == "my_hand")
        .expect("my_hand segment");
    let card_field_names = &hand_seg.fields[hand_seg.fields.len() - CARD_FEATS..];
    let idx_of = |name: &str| -> usize {
        card_field_names
            .iter()
            .position(|f| f == name)
            .unwrap_or_else(|| panic!("missing card feature {name}"))
    };
    let feats = |id: u32| enc.card_features(CardId::new(id));

    // 消滅の誘発条件は、消滅したカードと能力を持つ個体との関係と、カードの種類で区別できる。
    for card in [SELF_BANISH, ALLY_BANISH, ENEMY_BANISH] {
        assert_eq!(
            feats(card)[idx_of("card_watch_event_banished")],
            1.0,
            "card {card}"
        );
    }
    assert_eq!(feats(SELF_BANISH)[idx_of("card_watch_actor_this")], 1.0);
    assert_eq!(feats(ALLY_BANISH)[idx_of("card_watch_actor_this")], 0.0);
    assert_eq!(
        feats(ALLY_BANISH)[idx_of("card_watch_actor_other_ally")],
        1.0
    );
    assert_eq!(
        feats(ALLY_BANISH)[idx_of("card_watch_subject_kind_follower_or_amulet")],
        1.0
    );
    assert_eq!(feats(ENEMY_BANISH)[idx_of("card_watch_actor_enemy")], 1.0);
    assert_eq!(
        feats(ENEMY_BANISH)[idx_of("card_watch_subject_kind_follower")],
        1.0
    );
    assert_eq!(
        feats(ALLY_BANISH)[idx_of("card_watch_subject_kind_follower")],
        0.0
    );
    // 手札の最小コストの消滅は、普通の消滅と別。
    assert_eq!(
        feats(CHEAPEST)[idx_of("card_banish_cheapest_hand_card")],
        1.0
    );
    assert_eq!(
        feats(PLAIN_BANISH)[idx_of("card_banish_cheapest_hand_card")],
        0.0
    );
    // 消滅したフォロワーのコピーは、普通の召喚と別。
    assert_eq!(
        feats(COPY_BANISHED)[idx_of("card_copy_banished_to_board")],
        1.0
    );
    assert_eq!(
        feats(PLAIN_SUMMON)[idx_of("card_copy_banished_to_board")],
        0.0
    );
}

// 「その中の…を場に出す」段と、元のコストのカードの枚数を数える条件。
#[test]
fn test_set10_put_on_board_and_original_cost_count_features() {
    const PUT_DRAWN: u32 = 110;
    const PUT_CHOSEN: u32 = 111;
    const ORIGINAL_COST: u32 = 112;
    const BOARD_COUNT: u32 = 113;
    let mut db = test_db();
    let spell = |id: u32, effect: Effect| CardDef {
        id: CardId::new(id),
        name: format!("put on board feature spell {id}"),
        class: Class::Forest,
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![Ability::new(Trigger::Spell, effect)],
        ..Default::default()
    };
    db.insert(spell(
        PUT_DRAWN,
        Effect::PutOnBoard(EffectTarget::Added, CardFilter::default()),
    ));
    db.insert(spell(PUT_CHOSEN, Effect::PutFromHand(0)));
    db.insert(spell(
        ORIGINAL_COST,
        Effect::If(
            Cond::OwnCardsOfOriginalCostAtLeast {
                cost: 1,
                count: 2,
                other: false,
            },
            Box::new(Effect::Seq(Vec::new())),
        ),
    ));
    db.insert(spell(
        BOARD_COUNT,
        Effect::If(Cond::OwnBoardAtLeast(2), Box::new(Effect::Seq(Vec::new()))),
    ));
    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let hand_seg = spec
        .segments
        .iter()
        .find(|s| s.name == "my_hand")
        .expect("my_hand segment");
    let card_field_names = &hand_seg.fields[hand_seg.fields.len() - CARD_FEATS..];
    let idx_of = |name: &str| -> usize {
        card_field_names
            .iter()
            .position(|f| f == name)
            .unwrap_or_else(|| panic!("missing card feature {name}"))
    };
    let feats = |id: u32| enc.card_features(CardId::new(id));

    // 「その中の…を場に出す」は、選んだ手札を場に出す段と別の特徴になる。
    assert_eq!(feats(PUT_DRAWN)[idx_of("card_put_on_board")], 1.0);
    assert_eq!(feats(PUT_DRAWN)[idx_of("card_put_from_hand")], 0.0);
    assert_eq!(feats(PUT_CHOSEN)[idx_of("card_put_on_board")], 0.0);
    assert_eq!(feats(PUT_CHOSEN)[idx_of("card_put_from_hand")], 1.0);
    assert_ne!(feats(PUT_DRAWN), feats(PUT_CHOSEN));

    // 元のコストのカードの枚数を数える条件は、場のカードの枚数を見る条件と別。
    assert_eq!(
        feats(ORIGINAL_COST)[idx_of("card_cond_own_cards_of_original_cost")],
        1.0
    );
    assert_eq!(
        feats(BOARD_COUNT)[idx_of("card_cond_own_cards_of_original_cost")],
        0.0
    );
    assert_ne!(feats(ORIGINAL_COST), feats(BOARD_COUNT));
}

// 手札の条件つきの捨てる段・アミュレットの融合の見張り・最大体力の半減・融合を持つカードのドロー・左からn枚の対象。
#[test]
fn test_set10_hand_matching_and_amulet_fusion_features() {
    const AMULET_WATCHER: u32 = 120;
    const PLAIN_WATCHER: u32 = 121;
    const DISCARD_ALL: u32 = 122;
    const DISCARD_ONE: u32 = 123;
    const HALVE: u32 = 124;
    const DRAW_FUSION: u32 = 125;
    const LEFTMOST: u32 = 126;
    const DRAW_ORIGINAL: u32 = 128;
    const BANISH_ORIGINAL: u32 = 129;
    let mut db = test_db();
    let clue = CardFilter {
        kind: Some(CardKind::Amulet),
        tribe: Tribes::CLUE,
        ..CardFilter::ANY
    };
    let card = |id: u32, trigger: Trigger, effect: Effect| CardDef {
        id: CardId::new(id),
        name: format!("hand matching feature card {id}"),
        class: Class::Portal,
        kind: CardKind::Follower,
        cost: 2,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(trigger, effect)],
        ..Default::default()
    };
    db.insert(card(
        AMULET_WATCHER,
        Watch::on(Event::Fused)
            .by(Actor::Ally)
            .amulet_material()
            .into(),
        Effect::Damage(EffectTarget::EnemyLeader, 1.into()),
    ));
    db.insert(card(
        PLAIN_WATCHER,
        Watch::on(Event::Fused).by(Actor::Ally).into(),
        Effect::Damage(EffectTarget::EnemyLeader, 1.into()),
    ));
    db.insert(card(
        DISCARD_ALL,
        Trigger::Spell,
        Effect::DiscardHandMatching(clue.clone()),
    ));
    db.insert(card(
        DISCARD_ONE,
        Trigger::Spell,
        Effect::DiscardRandomHandMatching {
            filter: clue.clone(),
            then: Box::new(Effect::Damage(EffectTarget::EnemyLeader, 1.into())),
        },
    ));
    db.insert(card(HALVE, Trigger::Spell, Effect::HalveEnemyLeaderMaxLife));
    db.insert(card(
        DRAW_FUSION,
        Trigger::Spell,
        Effect::DrawFiltered(
            CardFilter {
                fusion: true,
                ..CardFilter::ANY
            },
            1,
        ),
    ));
    db.insert(card(
        LEFTMOST,
        Trigger::Spell,
        Effect::Buff(EffectTarget::LeftmostAllyFollowers(2), 1, 0),
    ));
    db.insert(card(
        DRAW_ORIGINAL,
        Trigger::Spell,
        Effect::DrawFiltered(
            CardFilter {
                min_original_cost: Some(5),
                ..CardFilter::ANY
            },
            1,
        ),
    ));
    db.insert(card(
        BANISH_ORIGINAL,
        Trigger::Spell,
        Effect::BanishDeck(CardFilter {
            max_original_cost: Some(4),
            ..CardFilter::ANY
        }),
    ));
    // 捨てる段のフィルターの欄も、引く段と同じ特徴に数える。
    const DISCARD_FUSION: u32 = 130;
    const DISCARD_ONE_ORIGINAL: u32 = 131;
    db.insert(card(
        DISCARD_FUSION,
        Trigger::Spell,
        Effect::DiscardHandMatching(CardFilter {
            fusion: true,
            ..CardFilter::ANY
        }),
    ));
    db.insert(card(
        DISCARD_ONE_ORIGINAL,
        Trigger::Spell,
        Effect::DiscardRandomHandMatching {
            filter: CardFilter {
                min_original_cost: Some(5),
                ..CardFilter::ANY
            },
            then: Box::new(Effect::Damage(EffectTarget::EnemyLeader, 1.into())),
        },
    ));

    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let hand_seg = spec
        .segments
        .iter()
        .find(|s| s.name == "my_hand")
        .expect("my_hand segment");
    let card_field_names = &hand_seg.fields[hand_seg.fields.len() - CARD_FEATS..];
    let idx_of = |name: &str| -> usize {
        card_field_names
            .iter()
            .position(|f| f == name)
            .unwrap_or_else(|| panic!("missing card feature {name}"))
    };
    let feats = |id: u32| enc.card_features(CardId::new(id));

    assert_eq!(
        feats(AMULET_WATCHER)[idx_of("card_watch_filter_amulet_material")],
        1.0
    );
    assert_eq!(
        feats(PLAIN_WATCHER)[idx_of("card_watch_filter_amulet_material")],
        0.0
    );
    assert_eq!(feats(PLAIN_WATCHER)[idx_of("card_watch_event_fused")], 1.0);
    assert_eq!(feats(PLAIN_WATCHER)[idx_of("card_watch_actor_ally")], 1.0);
    assert_eq!(
        feats(DISCARD_ALL)[idx_of("card_discard_hand_matching")],
        1.0
    );
    assert_eq!(
        feats(DISCARD_ONE)[idx_of("card_discard_hand_matching")],
        0.0
    );
    assert_eq!(
        feats(DISCARD_ONE)[idx_of("card_discard_random_hand_matching")],
        1.0
    );
    assert_eq!(
        feats(HALVE)[idx_of("card_halve_enemy_leader_max_life")],
        1.0
    );
    assert_eq!(feats(HALVE)[idx_of("card_enemy_max_life_down")], 1.0);
    assert_eq!(feats(DRAW_FUSION)[idx_of("card_filter_fusion")], 1.0);
    assert_eq!(feats(DRAW_FUSION)[idx_of("card_filter_original_cost")], 0.0);
    assert_eq!(
        feats(DRAW_ORIGINAL)[idx_of("card_filter_original_cost")],
        1.0
    );
    assert_eq!(feats(DRAW_ORIGINAL)[idx_of("card_filter_fusion")], 0.0);
    assert_eq!(feats(DRAW_FUSION)[idx_of("card_draw_total")], 0.1);
    assert_eq!(feats(DISCARD_FUSION)[idx_of("card_filter_fusion")], 1.0);
    assert_eq!(feats(DISCARD_ALL)[idx_of("card_filter_fusion")], 0.0);
    assert_eq!(
        feats(DISCARD_ONE_ORIGINAL)[idx_of("card_filter_original_cost")],
        1.0
    );
    assert_eq!(feats(DISCARD_ONE)[idx_of("card_filter_original_cost")], 0.0);
    assert_eq!(
        feats(BANISH_ORIGINAL)[idx_of("card_banish_deck_original_cost")],
        1.0
    );
    assert_eq!(
        feats(LEFTMOST)[idx_of("card_target_leftmost_followers")],
        1.0
    );
    assert_eq!(
        feats(DISCARD_ONE)[idx_of("card_damage_to_enemy_leader")],
        0.1
    );
}

// Xが「これで捨てた枚数」である値と、Xが相手リーダーの失った体力である値は、定数のXと区別する特徴になる。
#[test]
fn test_set10_x_sources_are_distinct_features() {
    const DISCARD_X: u32 = 130;
    const MISSING_LIFE_X: u32 = 131;
    const CONST_X: u32 = 132;
    let mut db = test_db();
    let spell = |id: u32, effect: Effect| CardDef {
        id: CardId::new(id),
        name: format!("x source feature spell {id}"),
        class: Class::Dragon,
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![Ability::new(Trigger::Spell, effect)],
        ..Default::default()
    };
    db.insert(spell(
        DISCARD_X,
        Effect::RepeatX(
            Value::DiscardedCount,
            Box::new(Effect::Damage(
                EffectTarget::RandomEnemyFollowers(1),
                8.into(),
            )),
        ),
    ));
    db.insert(spell(
        MISSING_LIFE_X,
        Effect::SplitDamage(EffectTarget::EnemyFollowers, Value::EnemyLeaderMissingLife),
    ));
    db.insert(spell(
        CONST_X,
        Effect::SplitDamage(EffectTarget::EnemyFollowers, Value::Const(3)),
    ));

    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let hand_seg = spec
        .segments
        .iter()
        .find(|s| s.name == "my_hand")
        .expect("my_hand segment");
    let card_field_names = &hand_seg.fields[hand_seg.fields.len() - CARD_FEATS..];
    let idx_of = |name: &str| -> usize {
        card_field_names
            .iter()
            .position(|f| f == name)
            .unwrap_or_else(|| panic!("missing card feature {name}"))
    };
    let feats = |id: u32| enc.card_features(CardId::new(id));

    assert_eq!(feats(DISCARD_X)[idx_of("card_x_discarded_count")], 1.0);
    assert_eq!(
        feats(DISCARD_X)[idx_of("card_x_enemy_leader_missing_life")],
        0.0
    );
    assert_eq!(
        feats(MISSING_LIFE_X)[idx_of("card_x_enemy_leader_missing_life")],
        1.0
    );
    assert_eq!(feats(MISSING_LIFE_X)[idx_of("card_x_discarded_count")], 0.0);
    assert_eq!(feats(CONST_X)[idx_of("card_x_discarded_count")], 0.0);
    assert_eq!(
        feats(CONST_X)[idx_of("card_x_enemy_leader_missing_life")],
        0.0
    );
    assert_ne!(feats(MISSING_LIFE_X), feats(CONST_X));
}

// 誘発条件で絞り込むタイプは、公式のタイプIDごとに特徴を持つ。
#[test]
fn test_watch_tribe_filter_covers_all_type_ids() {
    const MYSTERIA_WATCHER: u32 = 140;
    const GOLEM_WATCHER: u32 = 141;
    let mut db = test_db();
    let follower = |id: u32, tribe: Tribes| CardDef {
        id: CardId::new(id),
        name: format!("tribe filter watcher {id}"),
        class: Class::Rune,
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Watch::on(Event::Entered).by(Actor::Ally).tribe(tribe),
            Effect::Seq(Vec::new()),
        )],
        ..Default::default()
    };
    db.insert(follower(MYSTERIA_WATCHER, Tribes::from_id(11)));
    db.insert(follower(GOLEM_WATCHER, Tribes::from_id(12)));
    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let hand_seg = spec
        .segments
        .iter()
        .find(|s| s.name == "my_hand")
        .expect("my_hand segment");
    let card_field_names = &hand_seg.fields[hand_seg.fields.len() - CARD_FEATS..];
    let idx_of = |name: &str| -> usize {
        card_field_names
            .iter()
            .position(|f| f == name)
            .unwrap_or_else(|| panic!("missing card feature {name}"))
    };
    let mysterya = enc.card_features(CardId::new(MYSTERIA_WATCHER));
    assert_eq!(mysterya[idx_of("card_watch_filter_tribe_11")], 1.0);
    assert_eq!(mysterya[idx_of("card_watch_filter_tribe_12")], 0.0);
    let golem = enc.card_features(CardId::new(GOLEM_WATCHER));
    assert_eq!(golem[idx_of("card_watch_filter_tribe_12")], 1.0);
    assert_eq!(golem[idx_of("card_watch_filter_tribe_11")], 0.0);
}

/// 印刷されていないタイプの有無と、リーダーがこのターン中にダメージを受けたかを数値化する。
#[test]
fn granted_tribes_and_leader_damage_this_turn_are_encoded() {
    let db = test_db();
    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let deck = make_deck(30);
    let mut game = Game::new(&db, [deck.clone(), deck], 5).unwrap();
    game.phase = Phase::Main(Seat::First);
    let plain = test_unit(200, 10, CardKind::Follower, 1, 1);
    let mut granted = test_unit(201, 10, CardKind::Follower, 1, 1);
    granted.tribes = Tribes::SNOWMAN;
    game.players[Seat::First.index()].board = vec![plain, granted];
    game.players[Seat::Second.index()]
        .tally
        .leader_damaged_this_turn = true;

    let field =
        |viewer, segment, name| segment_field(&enc, spec, &db, &game, viewer, segment, name);
    let board = segment_values(&enc, spec, &db, &game, Seat::First, "my_board");
    let s = spec.segments.iter().find(|s| s.name == "my_board").unwrap();
    let at = s.fields.iter().position(|f| f == "added_tribes").unwrap();
    assert_eq!([board[at], board[s.fields.len() + at]], [0.0, 1.0]);
    assert_eq!(field(Seat::First, "me", "leader_damaged_this_turn"), 0.0);
    assert_eq!(field(Seat::First, "opp", "leader_damaged_this_turn"), 1.0);
    assert_eq!(field(Seat::Second, "me", "leader_damaged_this_turn"), 1.0);
}

#[test]
fn abilities_for_the_opponent_hand_tribes_and_leader_damage_have_card_features() {
    const GIVE: u32 = 90;
    let mut db = test_db();
    db.insert(CardDef {
        id: CardId::new(GIVE),
        name: "give, tribe and condition".to_string(),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![Ability::new(
            Trigger::Spell,
            Effect::Seq(vec![
                Effect::AddToOpponentHand(CardId::new(10), 2.into()),
                Effect::GrantTribes(EffectTarget::AllyFollowers, Tribes::SNOWMAN),
                Effect::If(
                    Cond::OwnLeaderDamagedThisTurn,
                    Box::new(Effect::Draw(1.into())),
                ),
            ]),
        )],
        ..Default::default()
    });
    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let hand = spec.segments.iter().find(|s| s.name == "my_hand").unwrap();
    let names = &hand.fields[hand.fields.len() - CARD_FEATS..];
    let value = |card: u32, name: &str| {
        let at = names.iter().position(|f| f == name).unwrap();
        enc.card_features(CardId::new(card))[at]
    };
    for (name, expected) in [
        ("card_add_to_opponent_hand", 0.2),
        ("card_grant_tribes", 1.0),
        ("card_cond_leader_damaged_this_turn", 1.0),
    ] {
        assert!((value(GIVE, name) - expected).abs() < 1e-6, "{name}");
        assert_eq!(value(10, name), 0.0, "{name}");
    }
}
