//! 1手の中の経過。

use crate::common::*;
use cardsim_core::effect;
use cardsim_core::effect::Target as EffectTarget;
use cardsim_core::moments::Moment;
use cardsim_core::{
    Ability, Action, CardDb, CardDef, CardId, CardKind, Class, Effect, EnterSource, Event, Game,
    InstanceId, Keywords, Phase, RandomValue, Rng, Seat, Target, Tribes, Trigger, TurnSide, Value,
    ViewEvent, Watch, Zone,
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
