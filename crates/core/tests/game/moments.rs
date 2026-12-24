//! 1手の中の経過。

use crate::common::*;
use cardsim_core::effect;
use cardsim_core::effect::Target as EffectTarget;
use cardsim_core::effect::{Gift, Until};
use cardsim_core::moments::Moment;
use cardsim_core::{
    Ability, Action, CardDb, CardDef, CardId, CardKind, Class, Crest, Effect, EnterSource, Event,
    Game, InstanceId, KeywordChange, Keywords, Phase, RandomValue, Rng, Seat, StatsChange, Target,
    Tribes, Trigger, TurnSide, Value, ViewEvent, Watch, Zone,
};

/// 能力を持つカードを足したデータベース。ダメージ・ドロー・破壊・カウントダウンが経過に出る。
fn moments_db() -> CardDb {
    let mut db = db();
    for card in [
        CardDef {
            id: CardId::new(20),
            name: "spell: 2 damage to the enemy leader".to_string(),
            class: Class::Neutral,
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![Ability::new(
                Trigger::Spell,
                Effect::Damage(EffectTarget::EnemyLeader, Value::Const(2)),
            )],
            ..Default::default()
        },
        CardDef {
            id: CardId::new(21),
            name: "spell: draw 2".to_string(),
            class: Class::Neutral,
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![Ability::new(Trigger::Spell, Effect::Draw(Value::Const(2)))],
            ..Default::default()
        },
        CardDef {
            id: CardId::new(22),
            name: "follower 2/1, fanfare: 1 damage to the enemy leader".to_string(),
            class: Class::Neutral,
            kind: CardKind::Follower,
            cost: 2,
            atk: 2,
            life: 1,
            abilities: vec![Ability::new(
                Trigger::Fanfare,
                Effect::Damage(EffectTarget::EnemyLeader, Value::Const(1)),
            )],
            ..Default::default()
        },
        CardDef {
            id: CardId::new(23),
            name: "follower 3/3, last words: draw 1".to_string(),
            class: Class::Neutral,
            kind: CardKind::Follower,
            cost: 3,
            atk: 3,
            life: 3,
            abilities: vec![Ability::new(
                Trigger::last_words(),
                Effect::Draw(Value::Const(1)),
            )],
            ..Default::default()
        },
        CardDef {
            id: CardId::new(24),
            name: "amulet, countdown 2".to_string(),
            class: Class::Neutral,
            kind: CardKind::Amulet,
            cost: 1,
            countdown: Some(2),
            ..Default::default()
        },
    ] {
        db.insert(card);
    }
    db
}

/// `ids` を繰り返して40枚にしたデッキ。
fn deck_of(ids: &[u32]) -> Vec<CardId> {
    (0..40).map(|i| CardId::new(ids[i % ids.len()])).collect()
}

/// 経過の記録は盤面を変えない：同じ seed と同じ手の列を `step` と `step_recording` で進め、毎手 `state_hash` と `Game` を比べる。
#[test]
fn recording_does_not_change_the_game() {
    let db = moments_db();
    let decks = [
        deck_of(&[1, 2, 4, 20, 22, 24]),
        deck_of(&[1, 3, 5, 21, 23, 24]),
    ];
    let mut saw_events = false;
    for seed in 0..8u64 {
        let mut plain = Game::new(&db, decks.clone(), seed).expect("the decks are valid");
        let mut recorded = plain.clone();
        let mut rng = Rng::new(seed ^ 0x5EED);
        for step in 0..400 {
            if plain.is_over() {
                break;
            }
            let legal = plain.legal_actions(&db);
            assert!(
                !legal.is_empty(),
                "seed {seed} step {step}: no legal action"
            );
            let action = legal[rng.below(legal.len())];
            let moments = recorded
                .step_recording(&db, action)
                .unwrap_or_else(|e| panic!("seed {seed} step {step}: {action:?} rejected: {e:?}"));
            plain
                .step(&db, action)
                .unwrap_or_else(|e| panic!("seed {seed} step {step}: {action:?} rejected: {e:?}"));
            assert_eq!(
                recorded, plain,
                "seed {seed} step {step}: the recorded game differs"
            );
            assert_eq!(
                recorded.state_hash(),
                plain.state_hash(),
                "seed {seed} step {step}: the recorded state hash differs"
            );
            assert!(
                !recorded.is_recording_moments(),
                "seed {seed} step {step}: the board keeps the moment log"
            );
            saw_events |= !moments.is_empty();
            for moment in &moments {
                assert!(
                    !moment.game.is_sealed(),
                    "seed {seed} step {step}: a moment keeps the history"
                );
                assert!(
                    !moment.game.is_recording_moments(),
                    "seed {seed} step {step}: a moment keeps the moment log"
                );
            }
        }
    }
    assert!(saw_events, "no step recorded a moment");
}

/// 選んだ行動の経過だけを記録する：`step_recording` は手の途中の出来事を返し、行動と行動の間の経過は空になる。
#[test]
fn a_step_returns_the_events_inside_it() {
    let db = moments_db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 3);
    let moments = game
        .step_recording(&db, Action::EndTurn)
        .expect("EndTurn is legal");
    // ターン終了と、次のターンの開始がこの手の中にある。
    assert!(
        moments
            .iter()
            .any(|m| matches!(m.event, ViewEvent::TurnEnded { seat: Seat::First }))
    );
    assert!(
        moments
            .iter()
            .any(|m| matches!(m.event, ViewEvent::TurnStarted { seat: Seat::Second }))
    );
    // ターン開始の処理（ドロー）も出来事として続く。
    let drawn = moments
        .iter()
        .position(|m| {
            matches!(
                m.event,
                ViewEvent::Drawn {
                    seat: Seat::Second,
                    ..
                }
            )
        })
        .expect("the second player draws at the start of its turn");
    let started = moments
        .iter()
        .position(|m| matches!(m.event, ViewEvent::TurnStarted { seat: Seat::Second }))
        .expect("the turn starts");
    assert!(started < drawn, "the draw comes after the turn starts");
    assert!(
        matches!(game.phase, Phase::Main(Seat::Second)),
        "the action ends in the second player's main phase"
    );
}

/// 引いたカードの種類を知る者は、隠れた領域の記録の同じ出来事（引いた `Enter`）と同じ。
#[test]
fn a_drawn_kind_has_the_same_knowers_as_the_trace() {
    let db = moments_db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 3);
    let start = game.trace().expect("the game is sealed").len();
    let moments = game
        .step_recording(&db, Action::EndTurn)
        .expect("EndTurn is legal");
    let drawn = moments
        .iter()
        .find(|m| {
            matches!(
                m.event,
                ViewEvent::Drawn {
                    seat: Seat::Second,
                    ..
                }
            )
        })
        .expect("the second player draws at the start of its turn");
    let ViewEvent::Drawn { card, .. } = drawn.event else {
        unreachable!("the moment is the draw found above");
    };
    let entered = game
        .trace()
        .expect("the game is sealed")
        .events()
        .skip(start)
        .find_map(|event| match event {
            Event::Enter {
                source: EnterSource::Drawn { .. },
                cards,
                ..
            } => Some(cards),
            _ => None,
        })
        .expect("the draw enters the hand");
    assert_eq!(
        card.known_to, entered.known_to,
        "the kind and the instance are known to the same player"
    );
    assert!(card.known_to.contains(Seat::Second));
    assert!(!card.known_to.contains(Seat::First));
}

/// 値で流す指し手でも、乱数で流した同じ指し手と同じ経過を返す。経過の記録は複製で写らないので、試す盤面へ移して戻す必要がある。
#[test]
fn a_given_value_step_returns_the_same_events_as_the_random_step() {
    let db = moments_db();
    let game = build_game(&db, [deck(1, 40), deck(1, 40)], 9);
    // 次のプレイヤーのターン開始のドローが乱数。
    let action = Action::EndTurn;
    let mut random = game.clone();
    let start = random.trace().expect("the game is sealed").len();
    let random_moments = random
        .step_recording(&db, action)
        .expect("EndTurn is legal");
    let values: Vec<RandomValue> = random
        .trace()
        .expect("the game is sealed")
        .events()
        .skip(start)
        .filter_map(|event| match event {
            Event::Random { value, .. } => Some(value.truth.clone()),
            _ => None,
        })
        .collect();
    assert!(!values.is_empty(), "the turn start draws a random card");

    let mut given = game.clone();
    given.give_values(values);
    let given_moments = given
        .step_recording(&db, action)
        .expect("the values replay the action");
    assert_eq!(given.state_hash(), random.state_hash());
    assert_eq!(
        given_moments.len(),
        random_moments.len(),
        "the same moments"
    );
    for (given, random) in given_moments.iter().zip(&random_moments) {
        assert_eq!(given.event, random.event);
        assert_eq!(given.known_to, random.known_to);
        // 乱数の状態は値の再生で作れないので、盤面のハッシュで比べる。
        assert_eq!(given.game.state_hash(), random.game.state_hash());
    }
}

/// 出来事の直後の盤面：リーダーへのダメージの `Moment` の盤面は、その量だけ体力が減っている。
#[test]
fn a_leader_damage_moment_has_the_board_just_after_it() {
    let db = db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 5);
    let turn = game.turn;
    player_mut(&mut game, Seat::First).board.push(make_unit(
        101,
        4,
        CardKind::Follower,
        2,
        1,
        Keywords::STORM,
        turn,
    ));
    let before = game.player(Seat::Second).life;
    let moments: Vec<Moment> = game
        .step_recording(
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Leader,
            },
        )
        .expect("the storm follower attacks the leader");
    let damaged = moments
        .iter()
        .find(|moment| {
            matches!(
                moment.event,
                ViewEvent::LeaderDamaged {
                    seat: Seat::Second,
                    ..
                }
            )
        })
        .expect("the leader is damaged");
    let ViewEvent::LeaderDamaged { amount, .. } = damaged.event else {
        unreachable!("the moment is the leader damage found above");
    };
    assert!(amount > 0);
    assert_eq!(damaged.game.player(Seat::Second).life, before - amount);
    assert_eq!(
        game.player(Seat::Second).life,
        before - amount,
        "the game after the step has the same life"
    );
    // 攻撃の瞬間の盤面は、攻撃した側の攻撃の回数をまだ数えている。
    let attacked = moments
        .iter()
        .find(|moment| matches!(moment.event, ViewEvent::Attacked { .. }))
        .expect("the attack is recorded");
    assert_eq!(attacked.game.player(Seat::First).board[0].attacks, 1);
}

/// 場のユニットへのダメージの `Moment` の盤面は、その量だけ体力が減っている。
#[test]
fn a_unit_damage_moment_has_the_board_just_after_it() {
    let db = db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 6);
    let turn = game.turn;
    player_mut(&mut game, Seat::First).board.push(make_unit(
        102,
        4,
        CardKind::Follower,
        2,
        1,
        Keywords::STORM,
        turn,
    ));
    let defender = make_unit(103, 2, CardKind::Follower, 1, 5, Keywords::NONE, 0);
    let defender_id = defender.id;
    player_mut(&mut game, Seat::Second).board.push(defender);
    let moments = game
        .step_recording(
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Follower(0),
            },
        )
        .expect("the storm follower attacks the follower");
    let damaged = moments
        .iter()
        .find(|moment| {
            matches!(
                moment.event,
                ViewEvent::UnitDamaged { unit, .. } if unit == defender_id
            )
        })
        .expect("the defender is damaged");
    let ViewEvent::UnitDamaged { amount, .. } = damaged.event else {
        unreachable!("the moment is the unit damage found above");
    };
    assert!(amount > 0);
    let hit = damaged
        .game
        .player(Seat::Second)
        .board
        .iter()
        .find(|unit| unit.id == defender_id)
        .expect("the defender is still on the board");
    assert_eq!(hit.life, 5 - amount);
}

/// 引いたときに働く能力の経過は、まとまりの記録を持たない盤面（封をしていない）でも持ち主だけが知る [rule:visible.hand-events]。
/// 能力の働き方だけで決める。
#[test]
fn a_drawn_trigger_stays_private_without_the_trace() {
    let mut db = moments_db();
    db.insert(CardDef {
        id: CardId::new(31),
        name: "follower 1/1, drawn: nothing".to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Watch::on(effect::Event::Drawn).at(Zone::HAND),
            Effect::Seq(Vec::new()),
        )],
        ..Default::default()
    });
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 21);
    // 後攻のデッキを、引いたときに働く能力のカード1枚だけにする。
    let top = deck_card(&mut game, 31);
    let p = player_mut(&mut game, Seat::Second);
    p.deck.clear();
    p.deck.push(top);
    let mut unsealed = game.clone();
    unsealed.detach_with_seed(5);
    let sealed_moments = game
        .step_recording(&db, Action::EndTurn)
        .expect("the turn ends");
    let unsealed_moments = unsealed
        .step_recording(&db, Action::EndTurn)
        .expect("the turn ends");
    let known_to = |moments: &[Moment]| {
        moments
            .iter()
            .find(|moment| {
                matches!(
                    moment.event,
                    ViewEvent::AbilityFired {
                        seat: Seat::Second,
                        ..
                    }
                )
            })
            .map(|moment| moment.known_to)
    };
    let with_trace = known_to(&sealed_moments).expect("the drawn trigger fires in the sealed game");
    let without_trace =
        known_to(&unsealed_moments).expect("the drawn trigger fires in the unsealed game");
    assert_eq!(
        with_trace, without_trace,
        "the owner is the same with and without the trace"
    );
    assert!(with_trace.contains(Seat::Second) && !with_trace.contains(Seat::First));
}

/// ターンが始まった盤面では、前のターンに使った攻撃の回数と資源（PP）が戻っている。
/// 戻ったことは別の出来事にせず、`TurnStarted` の盤面が持つ。
#[test]
fn the_turn_start_moment_has_the_resources_restored() {
    let db = db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 7);
    let mut unit = make_unit(700, 1, CardKind::Follower, 1, 1, Keywords::NONE, 0);
    unit.attacks = 1;
    assert!(unit.out_of_attacks(), "the unit has used its attack");
    player_mut(&mut game, Seat::Second).board.push(unit);
    let max_pp_before = game.player(Seat::Second).max_pp;
    let moments = game
        .step_recording(&db, Action::EndTurn)
        .expect("the turn ends");
    let started = moments
        .iter()
        .find(|m| matches!(m.event, ViewEvent::TurnStarted { seat: Seat::Second }))
        .expect("the turn starts");
    let started_me = &started.game.player(Seat::Second);
    assert!(!started_me.board[0].out_of_attacks());
    assert_eq!(
        started_me.max_pp,
        max_pp_before + 1,
        "the turn adds one max PP"
    );
    assert_eq!(
        started_me.pp, started_me.max_pp,
        "the PP is full when the turn starts"
    );
}

/// 土の印を足すカードと、印を持つアミュレットを足したデータベース。
fn sigil_db() -> CardDb {
    let mut db = moments_db();
    db.insert(CardDef {
        id: CardId::new(40),
        name: "sigil amulet".to_string(),
        class: Class::Neutral,
        kind: CardKind::Amulet,
        cost: 1,
        tribes: Tribes::EARTH_SIGIL,
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(41),
        name: "spell: 2 sigils".to_string(),
        class: Class::Neutral,
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![Ability::new(
            Trigger::Spell,
            Effect::AddEarthSigils {
                token: CardId::new(40),
                count: 2,
            },
        )],
        ..Default::default()
    });
    db
}

/// `game` の先攻が、土の印を足すスペルをプレイする。
fn play_sigil_spell(db: &CardDb, game: &mut Game) -> Vec<Moment> {
    let spell = deck_card(game, 41);
    let player = player_mut(game, Seat::First);
    player.hand.push(spell);
    let hand = player.hand.len() - 1;
    game.step_recording(db, Action::Play { hand })
        .expect("the spell is legal")
}

/// 場の印を増やすのは印の出来事で、ステータスの出来事ではない。
#[test]
fn adding_sigils_to_an_amulet_is_a_sigil_moment() {
    let db = sigil_db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 9);
    let mut amulet = make_unit_with_tribes(
        700,
        40,
        CardKind::Amulet,
        0,
        0,
        Keywords::NONE,
        0,
        Tribes::EARTH_SIGIL,
    );
    amulet.sigils = 1;
    let id = amulet.id;
    player_mut(&mut game, Seat::First).board.push(amulet);
    let moments = play_sigil_spell(&db, &mut game);
    let changed = moments
        .iter()
        .find(|m| matches!(m.event, ViewEvent::SigilsChanged { unit } if unit == id))
        .expect("the sigils are a moment");
    assert_eq!(changed.game.player(Seat::First).board[0].sigils, 3);
    assert!(
        !moments
            .iter()
            .any(|m| matches!(m.event, ViewEvent::StatsChanged { .. }))
    );
}

/// 印を足して新しく出たアミュレットは、出た後に印の数が変わる。
#[test]
fn a_new_amulet_enters_before_its_sigils_are_set() {
    let db = sigil_db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 10);
    let moments = play_sigil_spell(&db, &mut game);
    let sigils = |moment: &Moment| moment.game.player(Seat::First).board[0].sigils;
    let entered = moments
        .iter()
        .find(|m| matches!(m.event, ViewEvent::Entered { .. }))
        .expect("the amulet enters");
    assert_eq!(sigils(entered), 1);
    let changed = moments
        .iter()
        .find(|m| matches!(m.event, ViewEvent::SigilsChanged { .. }))
        .expect("the sigils are a moment");
    assert_eq!(sigils(changed), 2);
}

/// 同じカードが2枚あっても、能力の出来事で働いた個体を区別できる。
#[test]
fn an_ability_moment_names_the_unit_it_came_from() {
    let mut db = moments_db();
    db.insert(CardDef {
        id: CardId::new(42),
        name: "follower 1/1, turn start: nothing".to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Watch::on(effect::Event::TurnStart(TurnSide::Own)),
            Effect::Seq(Vec::new()),
        )],
        ..Default::default()
    });
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 11);
    let units = [700, 701].map(|id| {
        let unit = make_unit(id, 42, CardKind::Follower, 1, 1, Keywords::NONE, 0);
        let instance = unit.id;
        player_mut(&mut game, Seat::Second).board.push(unit);
        instance
    });
    let moments = game
        .step_recording(&db, Action::EndTurn)
        .expect("the turn ends");
    let sources: Vec<Option<InstanceId>> = moments
        .iter()
        .filter_map(|m| match m.event {
            ViewEvent::AbilityFired { source, .. } => Some(source),
            _ => None,
        })
        .collect();
    assert_eq!(sources, units.map(Some));
}

/// 【ラストワード】で働いた個体は場を離れた後でも公開の個体なので、出来事に出す。
#[test]
fn a_last_words_moment_names_the_unit_that_left() {
    let mut db = moments_db();
    db.insert(CardDef {
        id: CardId::new(43),
        name: "amulet, last words: nothing".to_string(),
        class: Class::Neutral,
        kind: CardKind::Amulet,
        cost: 1,
        abilities: vec![Ability::new(Trigger::last_words(), Effect::Seq(Vec::new()))],
        ..Default::default()
    });
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 12);
    let mut amulet = make_unit(700, 43, CardKind::Amulet, 0, 0, Keywords::NONE, 0);
    amulet.countdown = Some(1);
    let id = amulet.id;
    player_mut(&mut game, Seat::Second).board.push(amulet);
    let moments = game
        .step_recording(&db, Action::EndTurn)
        .expect("the turn ends");
    let fired = moments
        .iter()
        .find(|m| matches!(m.event, ViewEvent::AbilityFired { .. }))
        .expect("the last words fire");
    let ViewEvent::AbilityFired { source, .. } = fired.event else {
        unreachable!("the event was matched above");
    };
    assert_eq!(source, Some(id));
    assert!(fired.game.find_unit(id).is_none(), "the unit has left");
}

/// 手札からの消滅は、カードを持たない `BanishedFromHand` で表す（名前は出さない） [rule:leave.banish-hand-hidden]。
#[test]
fn a_banished_hand_card_is_a_count_only_moment() {
    let mut db = moments_db();
    db.insert(CardDef {
        id: CardId::new(44),
        name: "spell: banish the cheapest hand card".to_string(),
        class: Class::Neutral,
        kind: CardKind::Spell,
        cost: 0,
        abilities: vec![Ability::new(Trigger::Spell, Effect::BanishCheapestHandCard)],
        ..Default::default()
    });
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 13);
    // 手札：スペル（0コスト）、2コスト、3コスト。最小は2コスト。
    let spell = deck_card(&mut game, 44);
    let cheap = deck_card(&mut game, 2);
    let dear = deck_card(&mut game, 3);
    player_mut(&mut game, Seat::First).hand = vec![spell, cheap, dear];

    let moments = game
        .step_recording(&db, Action::Play { hand: 0 })
        .expect("the spell is legal");

    let banished = moments
        .iter()
        .find(|moment| {
            matches!(
                moment.event,
                ViewEvent::BanishedFromHand {
                    seat: Seat::First,
                    count: 1,
                }
            )
        })
        .expect("the hand move is a count-only moment");
    assert!(
        banished.known_to.contains(Seat::First) && banished.known_to.contains(Seat::Second),
        "both players see that a hand card was banished"
    );
    assert!(
        !moments
            .iter()
            .any(|moment| matches!(moment.event, ViewEvent::HandReduced { .. })),
        "the banish is not the generic hand reduction"
    );
    assert_eq!(game.player(Seat::First).banished, vec![CardId::new(2)]);
    assert_eq!(game.player(Seat::First).cemetery, 1, "only the spell");
}

/// 変化の中身と段を確かめるためのカードを追加する。
/// 自分のフォロワーすべてを対象にするスペルなら、選択を挟まずに経過を確かめられる。
fn change_db() -> CardDb {
    let mut db = moments_db();
    let spell = |id: u32, effects: Vec<Effect>| CardDef {
        id: CardId::new(id),
        name: format!("spell {id}"),
        class: Class::Neutral,
        kind: CardKind::Spell,
        cost: 0,
        abilities: effects
            .into_iter()
            .map(|effect| Ability::new(Trigger::Spell, effect))
            .collect(),
        ..Default::default()
    };
    let allies = EffectTarget::AllyFollowers;
    let gift = |keywords, until| Gift {
        keywords,
        rewrites: Vec::new(),
        until,
    };
    for card in [
        spell(BUFF, vec![Effect::Buff(allies.clone(), 2, 1)]),
        spell(DOUBLE, vec![Effect::DoubleStats(allies.clone())]),
        spell(
            UNTIL_END,
            vec![Effect::BuffUntilEndOfTurn(allies.clone(), 3)],
        ),
        spell(
            SET_ATK,
            vec![Effect::SetStats {
                target: allies.clone(),
                atk: Some(7.into()),
                life: None,
            }],
        ),
        spell(
            SET_BOTH,
            vec![Effect::SetStats {
                target: allies.clone(),
                atk: Some(1.into()),
                life: Some(1.into()),
            }],
        ),
        spell(HEAL, vec![Effect::Heal(allies.clone(), 4.into())]),
        spell(HEAL_FULL, vec![Effect::HealToFull(allies.clone())]),
        spell(
            GRANT_WARD,
            vec![Effect::Grant(allies.clone(), Keywords::WARD.into())],
        ),
        spell(
            GRANT_RUSH_UNTIL,
            vec![Effect::Grant(
                allies.clone(),
                gift(Keywords::RUSH, Until::EndOfTurn),
            )],
        ),
        spell(
            LOSE,
            vec![Effect::Lose(
                allies.clone(),
                Keywords::WARD | Keywords::RUSH,
            )],
        ),
        spell(LOSE_ALL, vec![Effect::LoseAbilities(allies.clone())]),
        spell(HURT, vec![Effect::Damage(allies.clone(), 1.into())]),
        spell(LOSE_LAST_WORDS, vec![Effect::LoseLastWords(allies.clone())]),
        spell(
            TICK,
            vec![Effect::AddCountdownTo(EffectTarget::AllyAmulets, -1)],
        ),
        spell(
            TWO_ABILITIES,
            vec![
                Effect::Damage(EffectTarget::EnemyLeader, 1.into()),
                Effect::Damage(EffectTarget::EnemyLeader, 1.into()),
            ],
        ),
        spell(
            LETHAL,
            vec![
                Effect::Damage(EffectTarget::EnemyLeader, 100.into()),
                Effect::Damage(EffectTarget::EnemyLeader, 1.into()),
            ],
        ),
        CardDef {
            abilities: vec![
                Ability::new(Trigger::Spell, Effect::GrantText(allies.clone(), 1)),
                Ability::granted(Trigger::last_words(), Effect::Draw(Value::Const(1))),
            ],
            ..spell(GRANT_TEXT, Vec::new())
        },
        CardDef {
            id: CardId::new(TARGET),
            name: "follower 2/5".to_string(),
            class: Class::Neutral,
            kind: CardKind::Follower,
            cost: 2,
            atk: 2,
            life: 5,
            ..Default::default()
        },
        CardDef {
            id: CardId::new(HIDING),
            name: "follower ambush, fanfare: 1 damage to the enemy leader".to_string(),
            class: Class::Neutral,
            kind: CardKind::Follower,
            cost: 0,
            atk: 1,
            life: 1,
            keywords: Keywords::AMBUSH,
            abilities: vec![Ability::new(
                Trigger::Fanfare,
                Effect::Damage(EffectTarget::EnemyLeader, Value::Const(1)),
            )],
            ..Default::default()
        },
        CardDef {
            id: CardId::new(EVOLVER),
            name: "follower, evolve: draw 1".to_string(),
            class: Class::Neutral,
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities: vec![Ability::new(Trigger::Evolve, Effect::Draw(Value::Const(1)))],
            ..Default::default()
        },
        CardDef {
            id: CardId::new(ACTING),
            name: "amulet, act 0: draw 1".to_string(),
            class: Class::Neutral,
            kind: CardKind::Amulet,
            cost: 1,
            abilities: vec![Ability::new(
                Trigger::Engage(0),
                Effect::Draw(Value::Const(1)),
            )],
            ..Default::default()
        },
    ] {
        db.insert(card);
    }
    db
}

const TARGET: u32 = 50;
const BUFF: u32 = 51;
const DOUBLE: u32 = 52;
const UNTIL_END: u32 = 53;
const SET_ATK: u32 = 54;
const SET_BOTH: u32 = 55;
const HEAL: u32 = 56;
const HEAL_FULL: u32 = 57;
const GRANT_WARD: u32 = 58;
const GRANT_RUSH_UNTIL: u32 = 59;
const LOSE: u32 = 60;
const LOSE_ALL: u32 = 61;
const HURT: u32 = 62;
const LOSE_LAST_WORDS: u32 = 63;
const TICK: u32 = 64;
const TWO_ABILITIES: u32 = 65;
const LETHAL: u32 = 66;
const GRANT_TEXT: u32 = 67;
const HIDING: u32 = 68;
const EVOLVER: u32 = 69;
const ACTING: u32 = 70;

/// 先攻の場に `TARGET` を置いた対局。体力は `life`（最大5）、持つキーワードは `keywords`。
fn with_target(db: &CardDb, life: i32, keywords: Keywords) -> (Game, InstanceId) {
    let mut game = build_game(db, [deck(1, 40), deck(1, 40)], 31);
    let mut unit = make_unit(700, TARGET, CardKind::Follower, 2, 5, keywords, 0);
    unit.life = life;
    let id = unit.id;
    player_mut(&mut game, Seat::First).board.push(unit);
    (game, id)
}

/// 先攻の手札を `card` だけにしてプレイし、経過を返す。
fn play_from_hand(db: &CardDb, game: &mut Game, card: u32) -> Vec<Moment> {
    let card = deck_card(game, card);
    player_mut(game, Seat::First).hand = vec![card];
    game.step_recording(db, Action::Play { hand: 0 })
        .expect("the card is playable")
}

/// 場の値の変化を表す出来事を発生順に返す。
fn changes(moments: &[Moment]) -> Vec<ViewEvent> {
    moments
        .iter()
        .map(|moment| moment.event)
        .filter(|event| {
            matches!(
                event,
                ViewEvent::StatsChanged { .. }
                    | ViewEvent::KeywordsChanged { .. }
                    | ViewEvent::CountdownChanged { .. }
                    | ViewEvent::TextGranted { .. }
                    | ViewEvent::LastWordsLost { .. }
            )
        })
        .collect()
}

fn stats(unit: InstanceId, change: StatsChange) -> ViewEvent {
    ViewEvent::StatsChanged { unit, change }
}

fn keywords_change(unit: InstanceId, change: KeywordChange) -> ViewEvent {
    ViewEvent::KeywordsChanged { unit, change }
}

/// 加減算による変化は増減量と期限の席を持つ。永続なら期限の席はない。
#[test]
fn an_added_stat_change_has_the_amounts_and_the_expiry_seat() {
    let db = change_db();
    let (mut game, unit) = with_target(&db, 5, Keywords::NONE);
    let added = |atk, life, until| StatsChange::Added { atk, life, until };
    assert_eq!(
        changes(&play_from_hand(&db, &mut game, BUFF)),
        vec![stats(unit, added(2, 1, None))]
    );
    // 4/6を2倍にしたときの増加量は+4/+6 [rule:stats.double]。
    assert_eq!(
        changes(&play_from_hand(&db, &mut game, DOUBLE)),
        vec![stats(unit, added(4, 6, None))]
    );
    assert_eq!(
        changes(&play_from_hand(&db, &mut game, UNTIL_END)),
        vec![stats(unit, added(3, 0, Some(Seat::First)))]
    );
}

/// 攻撃力・体力を指定する効果は、指定した値だけを記録する [rule:stats.set-overrides]。
#[test]
fn a_set_stat_change_has_only_the_stats_that_were_set() {
    let db = change_db();
    let (mut game, unit) = with_target(&db, 5, Keywords::NONE);
    assert_eq!(
        changes(&play_from_hand(&db, &mut game, SET_ATK)),
        vec![stats(
            unit,
            StatsChange::Set {
                atk: Some(7),
                life: None
            }
        )]
    );
    assert_eq!(
        changes(&play_from_hand(&db, &mut game, SET_BOTH)),
        vec![stats(
            unit,
            StatsChange::Set {
                atk: Some(1),
                life: Some(1)
            }
        )]
    );
}

/// 回復では実際に戻った体力を記録する。最大体力なら記録しない。
#[test]
fn a_healed_change_has_the_amount_actually_restored() {
    let db = change_db();
    for card in [HEAL, HEAL_FULL] {
        let (mut game, unit) = with_target(&db, 2, Keywords::NONE);
        assert_eq!(
            changes(&play_from_hand(&db, &mut game, card)),
            vec![stats(unit, StatsChange::Healed { amount: 3 })],
            "card {card}: 4 or full heal on a 2/5 restores 3"
        );
        assert_eq!(
            changes(&play_from_hand(&db, &mut game, card)),
            Vec::new(),
            "card {card}: nothing to restore"
        );
    }
}

/// 期限切れでは期限の席と、外れた攻撃力の増減やキーワードを記録する [rule:grant.expiry-seat]。
#[test]
fn an_expired_change_has_the_seat_and_what_was_taken_back() {
    let db = change_db();
    let (mut game, unit) = with_target(&db, 5, Keywords::NONE);
    play_from_hand(&db, &mut game, UNTIL_END);
    play_from_hand(&db, &mut game, GRANT_RUSH_UNTIL);
    let moments = game
        .step_recording(&db, Action::EndTurn)
        .expect("the turn ends");
    assert_eq!(
        changes(&moments),
        vec![
            stats(
                unit,
                StatsChange::Expired {
                    seat: Seat::First,
                    atk: 3
                }
            ),
            keywords_change(
                unit,
                KeywordChange::Expired {
                    seat: Seat::First,
                    keywords: Keywords::RUSH
                }
            ),
        ]
    );
}

/// キーワードの付与では、付与前から持っていたキーワードも省かず、期限の席とともに記録する。
#[test]
fn a_gained_keyword_change_lists_what_was_given() {
    let db = change_db();
    let (mut game, unit) = with_target(&db, 5, Keywords::WARD);
    assert_eq!(
        changes(&play_from_hand(&db, &mut game, GRANT_WARD)),
        vec![keywords_change(
            unit,
            KeywordChange::Gained {
                keywords: Keywords::WARD,
                until: None
            }
        )]
    );
    assert_eq!(
        changes(&play_from_hand(&db, &mut game, GRANT_RUSH_UNTIL)),
        vec![keywords_change(
            unit,
            KeywordChange::Gained {
                keywords: Keywords::RUSH,
                until: Some(Seat::First)
            }
        )]
    );
}

/// キーワードを失わせる効果では、実際に外れたキーワードだけを記録する。
#[test]
fn a_lost_keyword_change_lists_only_what_was_taken() {
    let db = change_db();
    let (mut game, unit) = with_target(&db, 5, Keywords::WARD);
    assert_eq!(
        changes(&play_from_hand(&db, &mut game, LOSE)),
        vec![keywords_change(
            unit,
            KeywordChange::Lost {
                keywords: Keywords::WARD
            }
        )]
    );
}

/// 攻撃やダメージを与える能力で【潜伏】が外れた場合も、キーワードの喪失として記録する [rule:keyword.ambush]。
#[test]
fn losing_ambush_by_attacking_or_damaging_is_a_lost_change() {
    let db = change_db();
    let lost = |unit| {
        keywords_change(
            unit,
            KeywordChange::Lost {
                keywords: Keywords::AMBUSH,
            },
        )
    };
    let (mut game, unit) = with_target(&db, 5, Keywords::AMBUSH | Keywords::STORM);
    let attack = game
        .step_recording(
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Leader,
            },
        )
        .expect("the storm follower attacks");
    assert_eq!(changes(&attack), vec![lost(unit)]);

    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 31);
    let played = play_from_hand(&db, &mut game, HIDING);
    let unit = game.player(Seat::First).board[0].id;
    assert_eq!(changes(&played), vec![lost(unit)]);
}

/// 【バリア】の消費はダメージの出来事より先に記録する。
#[test]
fn a_spent_barrier_is_reported_before_the_damage() {
    let db = change_db();
    let (mut game, unit) = with_target(&db, 5, Keywords::BARRIER);
    let moments = play_from_hand(&db, &mut game, HURT);
    assert_eq!(
        changes(&moments),
        vec![keywords_change(unit, KeywordChange::BarrierSpent)]
    );
    let order: Vec<ViewEvent> = moments
        .iter()
        .map(|moment| moment.event)
        .filter(|event| {
            matches!(
                event,
                ViewEvent::KeywordsChanged { .. } | ViewEvent::UnitDamaged { .. }
            )
        })
        .collect();
    assert_eq!(
        order,
        vec![
            keywords_change(unit, KeywordChange::BarrierSpent),
            ViewEvent::UnitDamaged { unit, amount: 0 },
        ]
    );
}

/// すべての能力を失わせる効果は専用の出来事として記録する。
#[test]
fn losing_all_abilities_is_its_own_change() {
    let db = change_db();
    let (mut game, unit) = with_target(&db, 5, Keywords::WARD);
    assert_eq!(
        changes(&play_from_hand(&db, &mut game, LOSE_ALL)),
        vec![keywords_change(unit, KeywordChange::AllAbilitiesLost)]
    );
}

/// 場のカードとクレストのカウントダウンは、変わった後の数を持つ。
#[test]
fn a_countdown_change_has_the_new_count() {
    let db = change_db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 32);
    let mut amulet = make_unit(700, 24, CardKind::Amulet, 0, 0, Keywords::NONE, 0);
    amulet.countdown = Some(3);
    let id = amulet.id;
    player_mut(&mut game, Seat::First).board.push(amulet);
    assert_eq!(
        changes(&play_from_hand(&db, &mut game, TICK)),
        vec![ViewEvent::CountdownChanged {
            unit: id,
            countdown: 2
        }]
    );

    let crest = test_id(701);
    player_mut(&mut game, Seat::Second)
        .leader_area
        .crests
        .push(Crest {
            id: crest,
            card: CardId::new(1),
            countdown: Some(2),
            once_used: false,
            options_used: 0,
        });
    let moments = game
        .step_recording(&db, Action::EndTurn)
        .expect("the turn ends");
    assert!(changes(&moments).contains(&ViewEvent::CountdownChanged {
        unit: crest,
        countdown: 1
    }));
}

/// テキストの付与は `Unit::granted` に追加した付与元のカードIDと能力番号を持つ。
#[test]
fn a_granted_text_is_named_by_its_card_and_ability() {
    let db = change_db();
    let (mut game, unit) = with_target(&db, 5, Keywords::NONE);
    assert_eq!(
        changes(&play_from_hand(&db, &mut game, GRANT_TEXT)),
        vec![ViewEvent::TextGranted {
            unit,
            card: CardId::new(GRANT_TEXT),
            ability: 1
        }]
    );
    assert_eq!(
        game.player(Seat::First).board[0].granted,
        vec![(CardId::new(GRANT_TEXT), 1)]
    );
}

/// 「【ラストワード】を失う」は、失うものが無くても出来事になる。
#[test]
fn losing_last_words_is_reported_even_without_one() {
    let db = change_db();
    let (mut game, unit) = with_target(&db, 5, Keywords::NONE);
    assert_eq!(
        changes(&play_from_hand(&db, &mut game, LOSE_LAST_WORDS)),
        vec![ViewEvent::LastWordsLost { unit }]
    );
}

/// 段の始まりと終わり、および段との前後関係を確かめる出来事を抜き出す。
fn section_events(moments: &[Moment]) -> Vec<ViewEvent> {
    moments
        .iter()
        .map(|moment| moment.event)
        .filter(|event| {
            matches!(
                event,
                ViewEvent::AbilityFired { .. }
                    | ViewEvent::DirectAbilityStarted { .. }
                    | ViewEvent::AbilityEnded { .. }
                    | ViewEvent::LeaderDamaged { .. }
                    | ViewEvent::Drawn { .. }
                    | ViewEvent::PutInCemetery { .. }
                    | ViewEvent::Entered { .. }
                    | ViewEvent::Evolved { .. }
                    | ViewEvent::StatsChanged { .. }
            )
        })
        .collect()
}

fn started(seat: Seat, source: Option<InstanceId>, card: u32) -> ViewEvent {
    ViewEvent::DirectAbilityStarted {
        seat,
        source,
        card: CardId::new(card),
    }
}

fn ended(seat: Seat, card: u32) -> ViewEvent {
    ViewEvent::AbilityEnded {
        seat,
        card: CardId::new(card),
    }
}

fn hit(amount: i32) -> ViewEvent {
    ViewEvent::LeaderDamaged {
        seat: Seat::Second,
        amount,
    }
}

/// スペルの能力が複数あっても段は1つ。墓場に置く出来事を含み、スペルの個体IDは出さない。
#[test]
fn a_spell_is_one_section_that_holds_its_cemetery_move() {
    let db = change_db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 33);
    let moments = play_from_hand(&db, &mut game, TWO_ABILITIES);
    assert_eq!(
        section_events(&moments),
        vec![
            started(Seat::First, None, TWO_ABILITIES),
            hit(1),
            hit(1),
            ViewEvent::PutInCemetery {
                seat: Seat::First,
                card: CardId::new(TWO_ABILITIES)
            },
            ended(Seat::First, TWO_ABILITIES),
        ]
    );
}

/// 【ファンファーレ】の段は場に出たフォロワーの個体IDを持つ。能力のないカードでは段を作らない。
#[test]
fn a_fanfare_opens_a_section_with_its_unit() {
    let db = change_db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 34);
    player_mut(&mut game, Seat::First).pp = 10;
    let moments = play_from_hand(&db, &mut game, 22);
    let unit = game.player(Seat::First).board[0].id;
    assert_eq!(
        section_events(&moments),
        vec![
            ViewEvent::Entered {
                seat: Seat::First,
                unit,
                card: CardId::new(22)
            },
            started(Seat::First, Some(unit), 22),
            hit(1),
            ended(Seat::First, 22),
        ]
    );

    let vanilla = play_from_hand(&db, &mut game, 1);
    assert!(
        !section_events(&vanilla).iter().any(|event| matches!(
            event,
            ViewEvent::DirectAbilityStarted { .. } | ViewEvent::AbilityEnded { .. }
        )),
        "a card without abilities opens no section"
    );
}

/// 【進化時】の段は `Evolved` の後で開き、進化の+2/+2の `StatsChanged` は足さない。能力を失ったフォロワーは段を作らない。
#[test]
fn an_evolve_ability_opens_a_section_after_the_evolution() {
    let db = change_db();
    for lost in [false, true] {
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 35);
        let turn = game.turn;
        let mut unit = make_unit(700, EVOLVER, CardKind::Follower, 1, 1, Keywords::NONE, turn);
        if lost {
            unit.held = cardsim_core::Held::NONE;
        }
        let id = unit.id;
        let p = player_mut(&mut game, Seat::First);
        p.board.push(unit);
        p.turns_taken = 6;
        p.ep = 2;
        let moments = game
            .step_recording(&db, Action::Evolve { unit: 0 })
            .expect("the follower evolves");
        let evolved = ViewEvent::Evolved {
            unit: id,
            super_evolve: false,
        };
        let drawn = moments
            .iter()
            .find_map(|m| matches!(m.event, ViewEvent::Drawn { .. }).then_some(m.event));
        let expected = match drawn {
            Some(drawn) => vec![
                evolved,
                started(Seat::First, Some(id), EVOLVER),
                drawn,
                ended(Seat::First, EVOLVER),
            ],
            None => vec![evolved],
        };
        assert_eq!(section_events(&moments), expected, "lost {lost}");
        assert_eq!(drawn.is_none(), lost, "the ability draws unless lost");
    }
}

/// 【アクト】の段はアミュレットの個体IDを持つ。
#[test]
fn an_act_opens_a_section_with_its_amulet() {
    let db = change_db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 36);
    let amulet = make_unit(700, ACTING, CardKind::Amulet, 0, 0, Keywords::NONE, 0);
    let id = amulet.id;
    player_mut(&mut game, Seat::First).board.push(amulet);
    let moments = game
        .step_recording(&db, Action::Engage { unit: 0 })
        .expect("the amulet acts");
    let events = section_events(&moments);
    assert_eq!(events.len(), 3, "{events:?}");
    assert_eq!(events[0], started(Seat::First, Some(id), ACTING));
    assert!(matches!(events[1], ViewEvent::Drawn { .. }));
    assert_eq!(events[2], ended(Seat::First, ACTING));
}

/// 処理待ちから働く【ラストワード】では、`AbilityFired` と `AbilityEnded` が同じカードを指す。
#[test]
fn a_queued_last_words_is_closed_by_the_ended_event() {
    let db = change_db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 37);
    let unit = make_unit(700, 23, CardKind::Follower, 3, 1, Keywords::NONE, 0);
    let id = unit.id;
    player_mut(&mut game, Seat::First).board.push(unit);
    let moments = play_from_hand(&db, &mut game, HURT);
    let events = section_events(&moments);
    let fired = events
        .iter()
        .position(|event| matches!(event, ViewEvent::AbilityFired { .. }))
        .expect("the last words fire");
    assert_eq!(
        events[fired],
        ViewEvent::AbilityFired {
            seat: Seat::First,
            source: Some(id),
            card: CardId::new(23)
        }
    );
    assert!(matches!(events[fired + 1], ViewEvent::Drawn { .. }));
    assert_eq!(events[fired + 2], ended(Seat::First, 23));
    // フォロワーを破壊したスペルの段が閉じてから【ラストワード】が働く。
    assert_eq!(events[fired - 1], ended(Seat::First, HURT));
}

/// 段の途中で決着しても、始まった段は閉じる。決着の後の能力は働かない。
#[test]
fn a_game_ending_inside_a_section_still_closes_it() {
    let db = change_db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 38);
    let moments = play_from_hand(&db, &mut game, LETHAL);
    assert!(game.is_over());
    assert_eq!(
        section_events(&moments),
        vec![
            started(Seat::First, None, LETHAL),
            hit(100),
            ViewEvent::PutInCemetery {
                seat: Seat::First,
                card: CardId::new(LETHAL)
            },
            ended(Seat::First, LETHAL),
        ]
    );
}
