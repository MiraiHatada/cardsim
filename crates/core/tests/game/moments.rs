//! 1手の中の経過。

use crate::cards::primitives::{SPELL, spell_db};
use crate::common::*;
use cardsim_core::effect;
use cardsim_core::effect::Target as EffectTarget;
use cardsim_core::effect::{Gift, RandomDamagePool, Until};
use cardsim_core::moments::Moment;
use cardsim_core::state::{DeckBottom, Outcome};
use cardsim_core::{
    Ability, Action, Actor, CardDb, CardDef, CardFilter, CardId, CardKind, ChoiceFilter, Class,
    Crest, Effect, EnterSource, Event, Evolution, FollowerStats, FusionFilter, Game, InstanceId,
    KeywordChange, Keywords, Phase, Pick, RandomValue, Rng, Seat, SeatSet, Stage, StageKind,
    StatsChange, Target, Tribes, Trigger, TurnSide, Value, Values, ViewEvent, Watch, Zone,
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

/// 乱数で進めた手をその結果の値で再生すると、経過が一致する。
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

    let (values, result) = game
        .clone()
        .step_recording_with(&db, action, Values::new(values));
    let (given, given_moments) =
        result.unwrap_or_else(|error| panic!("the values replay the action: {error:?} {values:?}"));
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

/// 永続の付与では、付与前から持っていたキーワードも省かずに記録する。期限つきなら期限の席も記録する。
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

/// 持っているキーワードは期限つきで重ねて付与されず、記録にも出ない [rule:grant.until-opponent-turn-end-own]。
#[test]
fn a_timed_grant_of_a_held_keyword_is_not_reported() {
    let db = change_db();
    let (mut game, _) = with_target(&db, 5, Keywords::RUSH);
    assert_eq!(
        changes(&play_from_hand(&db, &mut game, GRANT_RUSH_UNTIL)),
        vec![]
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
            seq_step: 0,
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

/// 各種の段とデッキ切れ、手札の上限を試すカードを加えたDB。
fn stage_db() -> CardDb {
    let mut db = change_db();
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
    let sweep = || Effect::Damage(EffectTarget::EnemyFollowersAndLeader, 1.into());
    for card in [
        spell(SWEEP, vec![sweep()]),
        spell(SWEEP_TWICE, vec![sweep(), sweep()]),
        spell(
            SPLIT,
            vec![Effect::SplitDamage(EffectTarget::EnemyFollowers, 3.into())],
        ),
        spell(
            RANDOM_HIT,
            vec![Effect::DamageRandom {
                pool: RandomDamagePool::EnemyFollowersAndLeader,
                amount: 1,
            }],
        ),
        spell(
            MEND,
            vec![Effect::Heal(EffectTarget::AllyFollowersAndLeader, 2.into())],
        ),
        spell(
            MEND_FULL,
            vec![Effect::HealToFull(EffectTarget::AllyFollowersAndLeader)],
        ),
        spell(
            BANISH_ALL,
            vec![Effect::Banish(EffectTarget::EnemyFollowers)],
        ),
        spell(
            BOUNCE_ALL,
            vec![Effect::ReturnToHand(EffectTarget::EnemyFollowers)],
        ),
        spell(STEAL, vec![Effect::StealCopy(EffectTarget::EnemyFollowers)]),
        spell(
            GIVE,
            vec![Effect::AddToOpponentHand(CardId::new(1), 1.into())],
        ),
        CardDef {
            id: CardId::new(STRIKER),
            name: "follower 2/5, strike: 5 damage to the enemy followers".to_string(),
            class: Class::Neutral,
            kind: CardKind::Follower,
            cost: 2,
            atk: 2,
            life: 5,
            keywords: Keywords::STORM,
            abilities: vec![Ability::new(
                Trigger::strike(),
                Effect::Damage(EffectTarget::EnemyFollowers, 5.into()),
            )],
            ..Default::default()
        },
        CardDef {
            id: CardId::new(DRAWER),
            name: "follower, in hand: draw on an ally play".to_string(),
            class: Class::Neutral,
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities: vec![Ability::new(
                Watch::on(effect::Event::Played)
                    .by(Actor::Ally)
                    .at(Zone::HAND),
                Effect::Draw(Value::Const(1)),
            )],
            ..Default::default()
        },
    ] {
        db.insert(card);
    }
    db
}

const SWEEP: u32 = 80;
const SWEEP_TWICE: u32 = 81;
const SPLIT: u32 = 82;
const RANDOM_HIT: u32 = 83;
const MEND: u32 = 84;
const MEND_FULL: u32 = 85;
const BANISH_ALL: u32 = 86;
const BOUNCE_ALL: u32 = 87;
const GIVE: u32 = 88;
const STRIKER: u32 = 89;
const DRAWER: u32 = 90;
const STEAL: u32 = 91;

/// 段の最初の経過の印。
fn head(kind: StageKind) -> Option<Stage> {
    Some(Stage { kind, first: true })
}

/// 直前の経過と同時に起きた経過の印。
fn also(kind: StageKind) -> Option<Stage> {
    Some(Stage { kind, first: false })
}

/// 値や場が変わる経過を、段の印と一緒に発生順に返す。能力の始まりと終わりなどは落とす。
fn staged(moments: &[Moment]) -> Vec<(Option<Stage>, ViewEvent)> {
    moments
        .iter()
        .filter(|moment| {
            matches!(
                moment.event,
                ViewEvent::UnitDamaged { .. }
                    | ViewEvent::LeaderDamaged { .. }
                    | ViewEvent::LeaderHealed { .. }
                    | ViewEvent::StatsChanged { .. }
                    | ViewEvent::KeywordsChanged { .. }
                    | ViewEvent::Destroyed { .. }
                    | ViewEvent::Banished { .. }
                    | ViewEvent::ReturnedToHand { .. }
                    | ViewEvent::SentToCemetery { .. }
            )
        })
        .map(|moment| (moment.stage, moment.event))
        .collect()
}

/// `seat` の場にフォロワー `card` を攻撃力 `atk`・体力 `life` で置き、個体のIDを返す。
fn place(
    game: &mut Game,
    seat: Seat,
    id: u32,
    card: u32,
    atk: i32,
    life: i32,
    keywords: Keywords,
) -> InstanceId {
    let unit = make_unit(id, card, CardKind::Follower, atk, life, keywords, 0);
    let instance = unit.id;
    player_mut(game, seat).board.push(unit);
    instance
}

fn unit_hit(unit: InstanceId, amount: i32) -> ViewEvent {
    ViewEvent::UnitDamaged { unit, amount }
}

fn destroyed(seat: Seat, unit: InstanceId, card: u32) -> ViewEvent {
    ViewEvent::Destroyed {
        seat,
        unit,
        card: CardId::new(card),
    }
}

/// 相手のリーダーとフォロワー全体へのダメージを1つの段にまとめる [rule:damage.followers-and-leader]。
/// 続く2体の破壊は別の段にまとめる [rule:resolve.step-check]。
#[test]
fn damage_to_a_leader_and_followers_is_one_stage_and_the_deaths_another() {
    let db = stage_db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 51);
    let a = place(&mut game, Seat::Second, 700, 1, 1, 1, Keywords::NONE);
    let b = place(&mut game, Seat::Second, 701, 1, 1, 1, Keywords::NONE);
    let moments = play_from_hand(&db, &mut game, SWEEP);
    assert_eq!(
        staged(&moments),
        vec![
            (head(StageKind::Damage), hit(1)),
            (also(StageKind::Damage), unit_hit(a, 1)),
            (also(StageKind::Damage), unit_hit(b, 1)),
            (head(StageKind::Leave), destroyed(Seat::Second, a, 1)),
            (also(StageKind::Leave), destroyed(Seat::Second, b, 1)),
        ]
    );
}

/// 同じ効果を2回繰り返すと、段も2つになる [rule:resolve.die-at-once]。
#[test]
fn the_same_damage_done_twice_makes_two_stages() {
    let db = stage_db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 52);
    let a = place(&mut game, Seat::Second, 700, 1, 1, 5, Keywords::NONE);
    let moments = play_from_hand(&db, &mut game, SWEEP_TWICE);
    let stage = [
        (head(StageKind::Damage), hit(1)),
        (also(StageKind::Damage), unit_hit(a, 1)),
    ];
    assert_eq!(staged(&moments), [stage, stage].concat());
}

/// 場に出た順に体力分ずつダメージを割りふる [rule:damage.distribute]。取り分が0の対象は経過に出ない [rule:damage.distribute-zero]。
#[test]
fn split_damage_is_its_own_stage_without_the_targets_that_get_nothing() {
    let db = stage_db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 53);
    let a = place(&mut game, Seat::Second, 700, 1, 1, 1, Keywords::NONE);
    let b = place(&mut game, Seat::Second, 701, 1, 1, 2, Keywords::NONE);
    place(&mut game, Seat::Second, 702, 1, 1, 5, Keywords::NONE);
    let moments = play_from_hand(&db, &mut game, SPLIT);
    assert_eq!(
        staged(&moments),
        vec![
            (head(StageKind::SplitDamage), unit_hit(a, 1)),
            (also(StageKind::SplitDamage), unit_hit(b, 2)),
            (head(StageKind::Leave), destroyed(Seat::Second, a, 1)),
            (also(StageKind::Leave), destroyed(Seat::Second, b, 1)),
        ]
    );
}

/// ランダムな対象へのダメージも `Damage` の段になる。
#[test]
fn random_damage_is_a_damage_stage() {
    let db = stage_db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 54);
    let moments = play_from_hand(&db, &mut game, RANDOM_HIT);
    assert_eq!(staged(&moments), vec![(head(StageKind::Damage), hit(1))]);
}

/// 自分のフォロワーと自分のリーダーの回復は同時 [rule:damage.heal-followers-and-leader]。
#[test]
fn healing_the_leader_and_followers_is_one_stage() {
    let db = stage_db();
    for card in [MEND, MEND_FULL] {
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 55);
        player_mut(&mut game, Seat::First).life -= 2;
        let a = place(&mut game, Seat::First, 700, 1, 1, 5, Keywords::NONE);
        player_mut(&mut game, Seat::First).board[0].life = 3;
        let moments = play_from_hand(&db, &mut game, card);
        assert_eq!(
            staged(&moments),
            vec![
                (
                    head(StageKind::Heal),
                    ViewEvent::LeaderHealed {
                        seat: Seat::First,
                        amount: 2
                    }
                ),
                (
                    also(StageKind::Heal),
                    stats(a, StatsChange::Healed { amount: 2 })
                ),
            ],
            "card {card}"
        );
    }
}

/// 同じ効果で場を離れるカードは1つの段にまとめる。手札が上限で墓場へ行くカードも含む [rule:zones.hand-limit]。
#[test]
fn leaving_the_board_by_an_effect_is_one_stage() {
    let db = stage_db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 56);
    let a = place(&mut game, Seat::Second, 700, 1, 1, 1, Keywords::NONE);
    let b = place(&mut game, Seat::Second, 701, 1, 1, 1, Keywords::NONE);
    let moments = play_from_hand(&db, &mut game, BANISH_ALL);
    let banished = |unit| ViewEvent::Banished {
        seat: Seat::Second,
        unit,
        card: CardId::new(1),
    };
    assert_eq!(
        staged(&moments),
        vec![
            (head(StageKind::Leave), banished(a)),
            (also(StageKind::Leave), banished(b)),
        ]
    );

    // 手札が8枚なら、1枚目は手札に戻り、2枚目は上限で墓場へ行く。
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 57);
    let hand = (0..8).map(|_| deck_card(&mut game, 1)).collect();
    player_mut(&mut game, Seat::Second).hand = hand;
    let a = place(&mut game, Seat::Second, 700, 1, 1, 1, Keywords::NONE);
    let b = place(&mut game, Seat::Second, 701, 1, 1, 1, Keywords::NONE);
    let moments = play_from_hand(&db, &mut game, BOUNCE_ALL);
    assert_eq!(
        staged(&moments),
        vec![
            (
                head(StageKind::Leave),
                ViewEvent::ReturnedToHand {
                    seat: Seat::Second,
                    unit: a,
                    card: CardId::new(1)
                }
            ),
            (
                also(StageKind::Leave),
                ViewEvent::SentToCemetery {
                    seat: Seat::Second,
                    unit: b,
                    card: CardId::new(1)
                }
            ),
        ]
    );
}

/// 消滅させてコピーを出す効果では、消滅だけが段に入り、コピーが出るのは段の外 [rule:leave.scope]。
#[test]
fn a_stolen_follower_leaves_in_a_stage_and_its_copy_enters_outside() {
    let db = stage_db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 67);
    let a = place(&mut game, Seat::Second, 700, 1, 1, 1, Keywords::NONE);
    let moments = play_from_hand(&db, &mut game, STEAL);
    assert_eq!(
        staged(&moments),
        vec![(
            head(StageKind::Leave),
            ViewEvent::Banished {
                seat: Seat::Second,
                unit: a,
                card: CardId::new(1)
            }
        )]
    );
    let entered = moments
        .iter()
        .find(|m| matches!(m.event, ViewEvent::Entered { .. }))
        .expect("the copy enters");
    assert_eq!(entered.stage, None);
}

/// 印の合算による消滅は1つの段にまとめ、場に残るアミュレットの印の数の変化は含めない [rule:sigil.enter]。
#[test]
fn amulets_banished_by_a_sigil_merge_leave_in_one_stage() {
    let db = sigil_db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 68);
    let olds = [700, 701].map(|id| {
        let mut amulet = make_unit_with_tribes(
            id,
            40,
            CardKind::Amulet,
            0,
            0,
            Keywords::NONE,
            0,
            Tribes::EARTH_SIGIL,
        );
        amulet.sigils = 1;
        let instance = amulet.id;
        player_mut(&mut game, Seat::First).board.push(amulet);
        instance
    });
    let moments = play_from_hand(&db, &mut game, 40);
    let banished = |unit| ViewEvent::Banished {
        seat: Seat::First,
        unit,
        card: CardId::new(40),
    };
    assert_eq!(
        staged(&moments),
        vec![
            (head(StageKind::Leave), banished(olds[1])),
            (also(StageKind::Leave), banished(olds[0])),
        ]
    );
    let changed = moments
        .iter()
        .find(|m| matches!(m.event, ViewEvent::SigilsChanged { .. }))
        .expect("the sigils are added up");
    assert_eq!(changed.stage, None);
    assert_eq!(changed.game.player(Seat::First).board[0].sigils, 3);
}

/// 破壊の代わりに消滅するフォロワーも、同時に破壊されるフォロワーと同じ段に入る [rule:leave.ghost]。
#[test]
fn a_death_replaced_by_banishing_stays_in_the_leave_stage() {
    let db = stage_db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 58);
    let a = place(
        &mut game,
        Seat::Second,
        700,
        1,
        1,
        1,
        Keywords::BANISH_ON_LEAVE,
    );
    let b = place(&mut game, Seat::Second, 701, 1, 1, 1, Keywords::NONE);
    let moments = play_from_hand(&db, &mut game, SWEEP);
    assert_eq!(
        staged(&moments)[3..],
        [
            (
                head(StageKind::Leave),
                ViewEvent::Banished {
                    seat: Seat::Second,
                    unit: a,
                    card: CardId::new(1)
                }
            ),
            (also(StageKind::Leave), destroyed(Seat::Second, b, 1)),
        ]
    );
}

/// 戦闘で双方が受けるダメージとフォロワーの【バリア】の消費は同じ段に入る [rule:combat.simultaneous]。
/// 【ドレイン】の回復はどの段にも入らず、【必殺】による破壊は次の段に入る。
#[test]
fn combat_damage_is_one_stage_that_holds_the_spent_barrier() {
    let db = stage_db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 59);
    player_mut(&mut game, Seat::First).life = 10;
    let attacker = place(
        &mut game,
        Seat::First,
        700,
        1,
        2,
        5,
        Keywords::STORM | Keywords::DRAIN | Keywords::BANE | Keywords::BARRIER,
    );
    let defender = place(&mut game, Seat::Second, 701, 1, 1, 5, Keywords::NONE);
    let moments = game
        .step_recording(
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Follower(0),
            },
        )
        .expect("the storm follower attacks");
    assert_eq!(
        staged(&moments),
        vec![
            (head(StageKind::Combat), unit_hit(defender, 2)),
            (
                also(StageKind::Combat),
                keywords_change(attacker, KeywordChange::BarrierSpent)
            ),
            (also(StageKind::Combat), unit_hit(attacker, 0)),
            (
                None,
                ViewEvent::LeaderHealed {
                    seat: Seat::First,
                    amount: 2
                }
            ),
            (head(StageKind::Leave), destroyed(Seat::Second, defender, 1)),
        ]
    );
}

/// ぶっとびの1ダメージは、戦闘の段にも破壊の段にも入らない [rule:evolve.knockout-timing]。
#[test]
fn the_knockout_damage_is_outside_the_stages() {
    let db = stage_db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 60);
    let attacker = place(&mut game, Seat::First, 700, 1, 3, 3, Keywords::STORM);
    player_mut(&mut game, Seat::First).board[0].evolution = Evolution::SuperEvolved;
    let defender = place(&mut game, Seat::Second, 701, 1, 1, 1, Keywords::NONE);
    let moments = game
        .step_recording(
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Follower(0),
            },
        )
        .expect("the storm follower attacks");
    assert_eq!(
        staged(&moments),
        vec![
            (head(StageKind::Combat), unit_hit(defender, 3)),
            (also(StageKind::Combat), unit_hit(attacker, 0)),
            (head(StageKind::Leave), destroyed(Seat::Second, defender, 1)),
            (None, hit(1)),
        ]
    );
}

/// リーダーへの攻撃のダメージも戦闘の段になる。
#[test]
fn attacking_the_leader_is_a_combat_stage() {
    let db = stage_db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 61);
    place(&mut game, Seat::First, 700, 1, 2, 1, Keywords::STORM);
    let moments = game
        .step_recording(
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Leader,
            },
        )
        .expect("the storm follower attacks");
    assert_eq!(staged(&moments), vec![(head(StageKind::Combat), hit(2))]);
}

/// 攻撃時の能力で対象が倒れると戦闘は起きず、戦闘の段は無い [rule:combat.triggers-first]。
#[test]
fn an_attack_that_the_strike_ability_ends_has_no_combat_stage() {
    let db = stage_db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 62);
    place(&mut game, Seat::First, 700, STRIKER, 2, 5, Keywords::STORM);
    let defender = place(&mut game, Seat::Second, 701, 1, 1, 5, Keywords::NONE);
    let moments = game
        .step_recording(
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Follower(0),
            },
        )
        .expect("the storm follower attacks");
    assert!(
        moments
            .iter()
            .any(|m| matches!(m.event, ViewEvent::Attacked { .. }))
    );
    assert_eq!(
        staged(&moments),
        vec![
            (head(StageKind::Damage), unit_hit(defender, 5)),
            (head(StageKind::Leave), destroyed(Seat::Second, defender, 1)),
        ]
    );
}

/// ターン開始時に空のデッキから引くと、死神のカードなら負け、勝利のカードなら勝ちになる [rule:zones.deck-out]。
/// 最後の経過には決着と終局後の盤面を記録し、両者に見せる。
#[test]
fn drawing_from_an_empty_deck_ends_in_a_deck_out_moment() {
    let db = stage_db();
    for (bottom, winner) in [
        (DeckBottom::Reaper, Seat::First),
        (DeckBottom::Victory, Seat::Second),
    ] {
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 63);
        let p = player_mut(&mut game, Seat::Second);
        p.deck.clear();
        p.deck_bottom = bottom;
        let moments = game
            .step_recording(&db, Action::EndTurn)
            .expect("the turn ends");
        let last = moments.last().expect("there are moments");
        assert_eq!(
            last.event,
            ViewEvent::DeckOut {
                seat: Seat::Second,
                bottom
            }
        );
        assert_eq!(last.stage, None);
        assert_eq!(last.known_to, SeatSet::ALL);
        assert_eq!(last.game.phase, Phase::Over(Outcome::Win(winner)));
    }
}

/// 手札で働く能力の解決中でも、デッキ切れによる決着は両者に見える。
#[test]
fn a_deck_out_inside_a_hand_ability_is_known_to_both() {
    let db = stage_db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 64);
    player_mut(&mut game, Seat::First).deck.clear();
    let drawer = deck_card(&mut game, DRAWER);
    let played = deck_card(&mut game, 1);
    player_mut(&mut game, Seat::First).hand = vec![played, drawer];
    let moments = game
        .step_recording(&db, Action::Play { hand: 0 })
        .expect("the follower is playable");
    let fired = moments
        .iter()
        .find(|m| matches!(m.event, ViewEvent::AbilityFired { .. }))
        .expect("the hand ability fires");
    assert_eq!(fired.known_to, SeatSet::of(Seat::First));
    let drawn_out = moments
        .iter()
        .find(|m| matches!(m.event, ViewEvent::DeckOut { .. }))
        .expect("the deck out is recorded");
    assert_eq!(drawn_out.known_to, SeatSet::ALL);
}

/// 燃えたカードがデッキから来たかどうかを経過に記録する。
#[test]
fn a_burned_card_tells_whether_it_came_from_the_deck() {
    let db = stage_db();
    let burned = |moments: &[Moment]| -> Vec<bool> {
        moments
            .iter()
            .filter_map(|m| match m.event {
                ViewEvent::Burned { from_deck, .. } => Some(from_deck),
                _ => None,
            })
            .collect()
    };
    let full_hand = |game: &mut Game| {
        let hand = (0..cardsim_core::state::MAX_HAND)
            .map(|_| deck_card(game, 1))
            .collect();
        player_mut(game, Seat::Second).hand = hand;
    };

    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 65);
    full_hand(&mut game);
    let moments = game
        .step_recording(&db, Action::EndTurn)
        .expect("the turn ends");
    assert_eq!(burned(&moments), [true]);

    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 66);
    full_hand(&mut game);
    let moments = play_from_hand(&db, &mut game, GIVE);
    assert_eq!(burned(&moments), [false]);
}

/// リーダーの印の出来事。
mod leader_marks {
    use crate::common::*;
    use cardsim_core::effect::{Rewrite, Target as EffectTarget, Until};
    use cardsim_core::moments::Moment;
    use cardsim_core::{
        Ability, Action, CardDb, CardDef, CardId, CardKind, Effect, Game, Keywords,
        LeaderMarkChange, LeaderMarks, Seat, StageKind, Target, Timed, Trigger, Value, ViewEvent,
    };

    /// 自分のリーダーに【バリア】を付与する。
    const BARRIER: u32 = 900;
    /// 相手のターン終了まで自分のリーダーに1以上のダメージを0にする能力を付与する。
    const SHIELD: u32 = 901;
    /// 相手のリーダーの受けるダメージを+1する。
    const PLUS_ONE: u32 = 902;
    /// 相手のリーダーの受けるダメージを+3する。
    const PLUS_THREE: u32 = 903;
    /// 相手のリーダーに0ダメージを与える。
    const ZERO_DAMAGE: u32 = 904;

    fn leader_db() -> CardDb {
        let mut db = db();
        let spell = |id: u32, effect: Effect| CardDef {
            id: CardId::new(id),
            name: format!("test spell {id}"),
            kind: CardKind::Spell,
            cost: 0,
            abilities: vec![Ability::new(Trigger::Spell, effect)],
            ..Default::default()
        };
        for card in [
            spell(
                BARRIER,
                Effect::Grant(EffectTarget::OwnLeader, Keywords::BARRIER.into()),
            ),
            spell(
                SHIELD,
                Effect::Grant(
                    EffectTarget::OwnLeader,
                    Rewrite::DamageCap { at_least: 1, to: 0 }.until(Until::OpponentTurnEnd),
                ),
            ),
            spell(
                PLUS_ONE,
                Effect::Grant(
                    EffectTarget::EnemyLeader,
                    Rewrite::DamageTakenPlus(1).into(),
                ),
            ),
            spell(
                PLUS_THREE,
                Effect::Grant(
                    EffectTarget::EnemyLeader,
                    Rewrite::DamageTakenPlus(3).into(),
                ),
            ),
            spell(
                ZERO_DAMAGE,
                Effect::Damage(EffectTarget::EnemyLeader, Value::Const(0)),
            ),
        ] {
            db.insert(card);
        }
        db
    }

    /// 先攻の手番で、先攻の手札が `hand` の盤面。
    fn game_with_hand(db: &CardDb, hand: &[u32]) -> Game {
        let mut game = build_game(db, [deck(1, 30), deck(1, 30)], 1);
        let me = player_mut(&mut game, Seat::First);
        me.hand = (900..)
            .zip(hand)
            .map(|(id, &card)| make_hand_card(id, card))
            .collect();
        me.pp = 10;
        me.max_pp = 10;
        game
    }

    fn step(game: &mut Game, db: &CardDb, action: Action) -> Vec<Moment> {
        game.step_recording(db, action).expect("a legal action")
    }

    /// 経過のうち、リーダーの印の変化。
    fn changes(moments: &[Moment]) -> Vec<(Seat, LeaderMarkChange)> {
        moments
            .iter()
            .filter_map(|m| match m.event {
                ViewEvent::LeaderMarksChanged { seat, change } => Some((seat, change)),
                _ => None,
            })
            .collect()
    }

    /// リーダーの印の変化とダメージを抽出する。段に属する場合は段の種類と段の先頭かどうかも返す。
    fn leader_events(moments: &[Moment]) -> Vec<(ViewEvent, Option<(StageKind, bool)>)> {
        moments
            .iter()
            .filter(|m| {
                matches!(
                    m.event,
                    ViewEvent::LeaderMarksChanged { .. } | ViewEvent::LeaderDamaged { .. }
                )
            })
            .map(|m| (m.event, m.stage.map(|stage| (stage.kind, stage.first))))
            .collect()
    }

    fn marks_of(game: &Game, seat: Seat) -> LeaderMarks {
        game.player(seat).leader_marks.current(LeaderMarks::NONE)
    }

    fn changed(seat: Seat, change: LeaderMarkChange) -> ViewEvent {
        ViewEvent::LeaderMarksChanged { seat, change }
    }

    /// 【バリア】を得たリーダーが攻撃を受けると、戦闘の段に【バリア】の消費と0ダメージがこの順で並ぶ [rule:damage.leader-barrier]。
    #[test]
    fn an_attack_spends_the_leader_barrier_in_the_combat_stage() {
        let db = leader_db();
        let mut game = game_with_hand(&db, &[BARRIER]);
        player_mut(&mut game, Seat::Second).board = vec![make_unit(
            600,
            1,
            CardKind::Follower,
            2,
            1,
            Keywords::STORM,
            0,
        )];
        let played = step(&mut game, &db, Action::Play { hand: 0 });
        assert_eq!(
            changes(&played),
            [(
                Seat::First,
                LeaderMarkChange::Gained {
                    marks: LeaderMarks::BARRIER,
                    until: None,
                }
            )]
        );
        step(&mut game, &db, Action::EndTurn);
        let attacked = step(
            &mut game,
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Leader,
            },
        );
        assert_eq!(
            leader_events(&attacked),
            [
                (
                    changed(Seat::First, LeaderMarkChange::BarrierSpent),
                    Some((StageKind::Combat, true))
                ),
                (
                    ViewEvent::LeaderDamaged {
                        seat: Seat::First,
                        amount: 0,
                    },
                    Some((StageKind::Combat, false))
                ),
            ]
        );
        assert_eq!(marks_of(&game, Seat::First), LeaderMarks::NONE);
    }

    /// 与えるダメージが0でも【バリア】を失う [rule:damage.rewrite-order]。【バリア】の消費と0ダメージは同じ `Damage` の段に入る。
    #[test]
    fn zero_damage_spends_the_leader_barrier() {
        let db = leader_db();
        let mut game = game_with_hand(&db, &[ZERO_DAMAGE]);
        player_mut(&mut game, Seat::Second).leader_marks = Timed::settled(LeaderMarks::BARRIER);
        let moments = step(&mut game, &db, Action::Play { hand: 0 });
        assert_eq!(
            leader_events(&moments),
            [
                (
                    changed(Seat::Second, LeaderMarkChange::BarrierSpent),
                    Some((StageKind::Damage, true))
                ),
                (
                    ViewEvent::LeaderDamaged {
                        seat: Seat::Second,
                        amount: 0,
                    },
                    Some((StageKind::Damage, false))
                ),
            ]
        );
        assert_eq!(marks_of(&game, Seat::Second), LeaderMarks::NONE);
    }

    /// 【バリア】とダメージを0にする能力の両方を持つ場合、失うのは【バリア】だけ [rule:damage.leader-barrier-and-shield]。
    #[test]
    fn only_the_barrier_is_spent_when_the_leader_also_has_a_shield() {
        let db = leader_db();
        let mut game = game_with_hand(&db, &[ZERO_DAMAGE]);
        player_mut(&mut game, Seat::Second).leader_marks =
            Timed::settled(LeaderMarks::BARRIER | LeaderMarks::DAMAGE_CAP_0);
        let moments = step(&mut game, &db, Action::Play { hand: 0 });
        assert_eq!(
            changes(&moments),
            [(Seat::Second, LeaderMarkChange::BarrierSpent)]
        );
        assert_eq!(marks_of(&game, Seat::Second), LeaderMarks::DAMAGE_CAP_0);
    }

    /// すでに持っている印は期限つきで重ねて付与しないので、獲得も記録しない [rule:grant.until-opponent-turn-end-own]。
    #[test]
    fn a_timed_grant_of_a_held_mark_is_not_recorded() {
        let db = leader_db();
        let mut game = game_with_hand(&db, &[SHIELD, SHIELD]);
        assert_eq!(
            changes(&step(&mut game, &db, Action::Play { hand: 0 })).len(),
            1
        );
        assert_eq!(changes(&step(&mut game, &db, Action::Play { hand: 0 })), []);
        assert_eq!(marks_of(&game, Seat::First), LeaderMarks::DAMAGE_CAP_0);
    }

    /// 永続の付与では、すでに持っている印でも獲得を記録する。
    #[test]
    fn a_permanent_grant_of_a_held_mark_is_recorded_again() {
        let db = leader_db();
        let mut game = game_with_hand(&db, &[BARRIER, BARRIER]);
        let first = step(&mut game, &db, Action::Play { hand: 0 });
        let second = step(&mut game, &db, Action::Play { hand: 0 });
        assert_eq!(changes(&first), changes(&second));
        assert_eq!(changes(&second).len(), 1);
    }

    /// 自分のターンに得た能力の期限が相手のターン終了時なら、そのときだけ期限切れを記録する [rule:grant.expiry-seat]。
    #[test]
    fn a_timed_shield_expires_once_at_the_end_of_its_seat_turn() {
        let db = leader_db();
        let mut game = game_with_hand(&db, &[SHIELD]);
        let played = step(&mut game, &db, Action::Play { hand: 0 });
        assert_eq!(
            changes(&played),
            [(
                Seat::First,
                LeaderMarkChange::Gained {
                    marks: LeaderMarks::DAMAGE_CAP_0,
                    until: Some(Seat::Second),
                }
            )]
        );
        assert_eq!(changes(&step(&mut game, &db, Action::EndTurn)), []);
        assert_eq!(
            changes(&step(&mut game, &db, Action::EndTurn)),
            [(
                Seat::First,
                LeaderMarkChange::Expired {
                    seat: Seat::Second,
                    marks: LeaderMarks::DAMAGE_CAP_0,
                }
            )]
        );
        assert_eq!(marks_of(&game, Seat::First), LeaderMarks::NONE);
    }

    /// 期限が来ても同じ印が永続の印として残る場合は、期限切れを記録しない [rule:grant.until-end-keeps-own]。
    #[test]
    fn a_mark_that_stays_permanently_is_not_reported_as_expired() {
        let db = leader_db();
        let mut game = game_with_hand(&db, &[]);
        let both = LeaderMarks::BARRIER | LeaderMarks::DAMAGE_CAP_0;
        player_mut(&mut game, Seat::First).leader_marks =
            Timed::from_parts(both, [LeaderMarks::NONE, both]);
        assert_eq!(changes(&step(&mut game, &db, Action::EndTurn)), []);
        assert_eq!(changes(&step(&mut game, &db, Action::EndTurn)), []);
        let marks = game.player(Seat::First).leader_marks;
        assert_eq!(marks.until(Seat::Second), LeaderMarks::NONE, "the box ends");
        assert_eq!(marks_of(&game, Seat::First), both);
    }

    /// 受けるダメージを増やす能力は重複し、得るたびに増加分を記録する [rule:damage.taken-plus-one-stacks]。
    #[test]
    fn each_damage_taken_bonus_is_recorded_with_its_amount() {
        let db = leader_db();
        let mut game = game_with_hand(&db, &[PLUS_ONE, PLUS_ONE]);
        let mut seen = changes(&step(&mut game, &db, Action::Play { hand: 0 }));
        seen.extend(changes(&step(&mut game, &db, Action::Play { hand: 0 })));
        let one = (
            Seat::Second,
            LeaderMarkChange::DamageTakenPlus { amount: 1 },
        );
        assert_eq!(seen, [one, one]);
        assert_eq!(game.player(Seat::Second).leader_damage_taken_bonus, 2);
    }

    /// 上限で頭打ちになったら実際に増えた分を記録し、増えなければ記録しない。
    #[test]
    fn a_saturated_damage_taken_bonus_records_only_what_grew() {
        let db = leader_db();
        let mut game = game_with_hand(&db, &[PLUS_THREE, PLUS_THREE]);
        player_mut(&mut game, Seat::Second).leader_damage_taken_bonus = u8::MAX - 1;
        assert_eq!(
            changes(&step(&mut game, &db, Action::Play { hand: 0 })),
            [(
                Seat::Second,
                LeaderMarkChange::DamageTakenPlus { amount: 1 }
            )]
        );
        assert_eq!(changes(&step(&mut game, &db, Action::Play { hand: 0 })), []);
    }
}

/// `actions` を順に進め、経過をつなげて返す。
fn record(db: &CardDb, game: &mut Game, actions: &[Action]) -> Vec<Moment> {
    actions
        .iter()
        .flat_map(|&action| {
            game.step_recording(db, action)
                .unwrap_or_else(|e| panic!("step {action:?}: {e:?} {:?}", game.legal_actions(db)))
        })
        .collect()
}

/// `wanted` を満たす出来事とその公開範囲を発生順に返す。
fn picked(moments: &[Moment], wanted: fn(&ViewEvent) -> bool) -> Vec<(ViewEvent, SeatSet)> {
    moments
        .iter()
        .filter(|moment| wanted(&moment.event))
        .map(|moment| (moment.event, moment.known_to))
        .collect()
}

/// 先攻の手札を `hand` のカードにする。
fn hold(game: &mut Game, hand: &[u32]) {
    let cards = hand.iter().map(|&card| deck_card(game, card)).collect();
    player_mut(game, Seat::First).hand = cards;
}

/// `Played` は、払ったPP・適用した【エンハンス】の値・プレイした別の形を持つ [rule:accelerate.auto]。
#[test]
fn a_played_moment_tells_the_paid_pp_the_enhance_and_the_played_form() {
    const ENHANCED: u32 = 80;
    const LARGE: u32 = 81;
    const FORM: u32 = 82;
    let mut db = db();
    for card in [
        CardDef {
            id: CardId::new(ENHANCED),
            name: "spell cost 1, enhance 3".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            enhance: vec![3],
            ..Default::default()
        },
        CardDef {
            id: CardId::new(LARGE),
            name: "follower cost 6 with a form of cost 2".to_string(),
            kind: CardKind::Follower,
            cost: 6,
            atk: 6,
            life: 6,
            alt_forms: vec![CardId::new(FORM)],
            ..Default::default()
        },
        CardDef {
            id: CardId::new(FORM),
            name: "the form of cost 2".to_string(),
            kind: CardKind::Spell,
            cost: 2,
            ..Default::default()
        },
    ] {
        db.insert(card);
    }
    let played = |card: u32, pp: u8| {
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        let me = player_mut(&mut game, Seat::First);
        me.max_pp = pp;
        me.pp = pp;
        let moments = play_from_hand(&db, &mut game, card);
        picked(&moments, |e| matches!(e, ViewEvent::Played { .. }))
    };
    let told = |card: u32, paid: u8, enhance: u8, played_as: Option<u32>| {
        vec![(
            ViewEvent::Played {
                seat: Seat::First,
                card: CardId::new(card),
                paid,
                enhance,
                played_as: played_as.map(CardId::new),
            },
            SeatSet::ALL,
        )]
    };
    assert_eq!(played(ENHANCED, 5), told(ENHANCED, 3, 3, None));
    assert_eq!(played(ENHANCED, 2), told(ENHANCED, 1, 0, None));
    assert_eq!(played(LARGE, 3), told(LARGE, 2, 0, Some(FORM)));
}

const FUSER: u32 = 83;
const TRANSFORMING_FUSER: u32 = 84;
const TRANSFORMING_IN_HAND: u32 = 85;
const INTO: u32 = 2;

fn fusion_moment_db() -> CardDb {
    let mut db = db();
    let fused = |id: u32, effect: Effect| CardDef {
        id: CardId::new(id),
        name: format!("fuser {id}"),
        kind: CardKind::Follower,
        cost: 2,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(Trigger::Fused, effect).choose(
            ChoiceFilter::FusionMaterial(FusionFilter::Kind {
                kind: None,
                class: None,
                tribe: Tribes::NONE,
            }),
            9,
        )],
        ..Default::default()
    };
    db.insert(fused(FUSER, Effect::Seq(Vec::new())));
    db.insert(fused(
        TRANSFORMING_FUSER,
        Effect::TransformThis(CardId::new(INTO)),
    ));
    db.insert(CardDef {
        id: CardId::new(TRANSFORMING_IN_HAND),
        name: "end of own turn, in hand: transforms".to_string(),
        kind: CardKind::Follower,
        cost: 2,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Watch::on(effect::Event::TurnEnd(TurnSide::Own)).at(Zone::HAND),
            Effect::TransformThis(CardId::new(INTO)),
        )],
        ..Default::default()
    });
    db
}

/// 【融合】では融合したカードと素材の枚数を両者に知らせる [rule:fusion.revealed]。手札の減少は別に記録しない。
#[test]
fn a_fusion_moment_names_the_card_that_fused_and_the_number_of_materials() {
    let db = fusion_moment_db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
    hold(&mut game, &[FUSER, 1, 1]);
    let moments = record(
        &db,
        &mut game,
        &[
            Action::Fuse { hand: 0 },
            Action::Choose(Pick::Hand(1)),
            Action::Choose(Pick::Hand(2)),
        ],
    );
    assert_eq!(
        picked(&moments, |e| matches!(
            e,
            ViewEvent::Fused { .. } | ViewEvent::HandReduced { .. }
        )),
        [(
            ViewEvent::Fused {
                seat: Seat::First,
                card: CardId::new(FUSER),
                materials: 2
            },
            SeatSet::ALL
        )]
    );
}

/// 封をした対局と、封を解いた対局。
fn sealed_and_unsealed(db: &CardDb) -> [Game; 2] {
    let sealed = build_game(db, [deck(1, 40), deck(1, 40)], 1);
    let mut unsealed = sealed.clone();
    unsealed.detach_with_seed(2);
    assert!(sealed.trace().is_some() && unsealed.trace().is_none());
    [sealed, unsealed]
}

#[test]
fn a_card_that_transforms_itself_by_its_fusion_ability_tells_the_new_card() {
    let db = fusion_moment_db();
    for mut game in sealed_and_unsealed(&db) {
        hold(&mut game, &[TRANSFORMING_FUSER, 1]);
        let moments = record(
            &db,
            &mut game,
            &[Action::Fuse { hand: 0 }, Action::Choose(Pick::Hand(1))],
        );
        assert_eq!(
            picked(&moments, |e| matches!(
                e,
                ViewEvent::Fused { .. } | ViewEvent::FusedTransformed { .. }
            )),
            [
                (
                    ViewEvent::Fused {
                        seat: Seat::First,
                        card: CardId::new(TRANSFORMING_FUSER),
                        materials: 1
                    },
                    SeatSet::ALL
                ),
                (
                    ViewEvent::FusedTransformed {
                        seat: Seat::First,
                        card: CardId::new(INTO)
                    },
                    SeatSet::ALL
                ),
            ]
        );
        let transformed = moments
            .iter()
            .find(|m| matches!(m.event, ViewEvent::FusedTransformed { .. }))
            .expect("the transform is told");
        assert_eq!(
            transformed.game.player(Seat::First).hand[0].card(),
            CardId::new(INTO),
            "told after the card is replaced"
        );
    }
}

/// 手札のカードが自身の能力で変身しても相手には見えない [rule:visible.hand-events]。
#[test]
fn a_transform_by_a_hand_ability_is_not_told() {
    let db = fusion_moment_db();
    for mut game in sealed_and_unsealed(&db) {
        hold(&mut game, &[TRANSFORMING_IN_HAND]);
        let moments = record(&db, &mut game, &[Action::EndTurn]);
        assert_eq!(
            game.player(Seat::First).hand[0].card(),
            CardId::new(INTO),
            "the hand ability transformed the card"
        );
        assert_eq!(
            picked(&moments, |e| matches!(
                e,
                ViewEvent::FusedTransformed { .. }
            )),
            []
        );
    }
}

/// 手札のカードのコピーには場に出た時点でコピーの印が付いている [rule:hand-to-board.copy]。
#[test]
fn a_copy_of_a_hand_card_is_already_marked_when_it_enters() {
    let db = spell_db(
        Effect::CopyChosenToBoard(0),
        Some(ChoiceFilter::AllyHandCard),
    );
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
    hold(&mut game, &[SPELL, 2]);
    let moments = record(
        &db,
        &mut game,
        &[Action::Play { hand: 0 }, Action::Choose(Pick::Hand(0))],
    );
    let entered = moments
        .iter()
        .find(|m| matches!(m.event, ViewEvent::Entered { .. }))
        .expect("the copy enters");
    assert_eq!(
        entered.game.player(Seat::First).board[0].copy_source,
        InstanceId::HAND_COPY
    );
}

/// 場が埋まった状態で `effect` を持つスペルをプレイし、解決後の盤面とすぐ消滅したカードの出来事を返す。
/// 場の5体はすべてカード3。0番はダメージを受けて3/1（最大体力3）、残りの4体は3/10。
fn cast_on_a_full_board(
    effect: Effect,
    choose: Option<ChoiceFilter>,
    picks: &[Pick],
) -> (Game, Vec<(ViewEvent, SeatSet)>) {
    let db = spell_db(effect, choose);
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
    hold(&mut game, &[SPELL, 2]);
    let board = (0..5)
        .map(|i| {
            let life = if i == 0 { 1 } else { 10 };
            let mut unit = make_unit(900 + i, 3, CardKind::Follower, 3, life, Keywords::NONE, 0);
            if i == 0 {
                unit.max_life = 3;
            }
            unit
        })
        .collect();
    player_mut(&mut game, Seat::First).board = board;
    let mut actions = vec![Action::Play { hand: 0 }];
    actions.extend(picks.iter().map(|&pick| Action::Choose(pick)));
    let moments = record(&db, &mut game, &actions);
    for moment in &moments {
        if let ViewEvent::Vanished { seat, card, .. } = moment.event {
            let banished = &moment.game.player(seat).banished;
            assert_eq!(banished.last(), Some(&card), "told after it is banished");
        }
    }
    let vanished = picked(&moments, |e| matches!(e, ViewEvent::Vanished { .. }));
    (game, vanished)
}

/// 場が埋まっていてすぐ消滅したカードを両者に知らせる [rule:zones.board-overflow-created]。
/// フォロワーなら現れたときの攻撃力と体力も知らせる [fact:screen.vanishing-card]。
#[test]
fn a_card_that_vanishes_on_a_full_board_is_told_from_every_way_of_arriving() {
    let vanished = |card: u32, stats: Option<(i32, i32)>| {
        vec![(
            ViewEvent::Vanished {
                seat: Seat::First,
                card: CardId::new(card),
                stats: stats.map(|(atk, life)| FollowerStats { atk, life }),
            },
            SeatSet::ALL,
        )]
    };

    // 名指しのカードを出す。
    let summon = |card: u32| Effect::Summon(CardId::new(card), 1.into());
    assert_eq!(
        cast_on_a_full_board(summon(2), None, &[]).1,
        vanished(2, Some((2, 2)))
    );
    assert_eq!(
        cast_on_a_full_board(summon(9), None, &[]).1,
        vanished(9, None)
    );

    // 手札のカードのコピー。
    let (game, told) = cast_on_a_full_board(
        Effect::CopyChosenToBoard(0),
        Some(ChoiceFilter::AllyHandCard),
        &[Pick::Hand(0)],
    );
    assert_eq!(told, vanished(2, Some((2, 2))));
    assert_eq!(game.player(Seat::First).hand.len(), 1, "the card stays");

    // 0番のフォロワーを破壊し、空いた枠を埋めてから【リアニメイト】で出し直す。
    let (_, told) = cast_on_a_full_board(
        Effect::Seq(vec![
            Effect::Damage(EffectTarget::AllyFollowers, 1.into()),
            summon(1),
            Effect::Reanimate(9),
        ]),
        None,
        &[],
    );
    assert_eq!(told, vanished(3, Some((3, 3))));

    // 場のカードのコピー。受けたダメージも入る [rule:copy.inherits]。
    let (_, told) = cast_on_a_full_board(
        Effect::CopyToBoard(EffectTarget::Chosen(0), 1.into()),
        Some(ChoiceFilter::AllyFollower),
        &[Pick::Ally(0)],
    );
    assert_eq!(told, vanished(3, Some((3, 1))));
}

/// 場が埋まっていて手札やデッキに残るカードは場に現れず、消滅しない [rule:zones.board-overflow-kept]。
#[test]
fn a_card_kept_off_a_full_board_is_not_told_as_vanished() {
    let (game, told) = cast_on_a_full_board(
        Effect::PutFromHand(0),
        Some(ChoiceFilter::AllyHandCard),
        &[Pick::Hand(0)],
    );
    assert_eq!(told, []);
    assert_eq!(game.player(Seat::First).hand.len(), 1);

    let from_deck = Effect::SummonFromDeck {
        filter: CardFilter::ANY,
        count: 1,
        distinct: false,
    };
    assert_eq!(cast_on_a_full_board(from_deck, None, &[]).1, []);
}

/// ほかの出来事を伴わないデッキの枚数の変化は、効果1回ごとに減少分と増加分を分けて両者に知らせる [rule:visible.counts]。
#[test]
fn a_deck_count_change_without_another_event_is_told_once_for_each_direction() {
    let changes = |effect: Effect, cards: &[u32]| {
        let db = spell_db(effect, None);
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        hold(&mut game, &[SPELL]);
        set_deck(&mut game, Seat::First, cards);
        let moments = record(&db, &mut game, &[Action::Play { hand: 0 }]);
        let mut len = cards.len() as i32;
        let mut amounts = Vec::new();
        for moment in &moments {
            if let ViewEvent::DeckCountChanged { seat, amount } = moment.event {
                assert_eq!((seat, moment.known_to), (Seat::First, SeatSet::ALL));
                len += amount;
                assert_eq!(moment.game.player(seat).deck.len() as i32, len);
                amounts.push(amount);
            }
        }
        assert_eq!(game.player(Seat::First).deck.len() as i32, len);
        amounts
    };
    assert_eq!(changes(Effect::AddToDeck(CardId::new(1), 2), &[1]), [2]);
    assert_eq!(
        changes(
            Effect::Seq(vec![
                Effect::Summon(CardId::new(2), 1.into()),
                Effect::Damage(EffectTarget::AllyFollowers, 5.into()),
                Effect::AddDestroyedHighestCostToDeck,
            ]),
            &[1]
        ),
        [1]
    );
    assert_eq!(
        changes(Effect::BanishDeck(CardFilter::ANY), &[1, 1, 1]),
        [-3]
    );
    assert_eq!(changes(Effect::BanishDeck(CardFilter::ANY), &[]), []);
    assert_eq!(changes(Effect::DedupeDeck, &[1, 1, 1, 2, 2]), [-3]);
    assert_eq!(changes(Effect::DedupeDeck, &[1, 2]), []);
    let replace = Effect::ReplaceDeck(vec![CardId::new(1), CardId::new(2)]);
    assert_eq!(changes(replace.clone(), &[1, 1, 1]), [-3, 2]);
    assert_eq!(changes(replace, &[]), [2]);
}
