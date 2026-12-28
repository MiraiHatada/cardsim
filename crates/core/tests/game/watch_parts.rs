//! 進化の方法と攻撃の相手による誘発条件の照合。

use crate::common::*;
use cardsim_core::effect::{Event, EvolveKind, Target as EffectTarget};
use cardsim_core::{
    Ability, Action, Actor, AttackTargetKind, CardDb, CardDef, CardId, CardKind, Cond, Effect,
    Evolution, EvolutionKind, EvolutionMethod, Keywords, Seat, Target, Trigger, TurnSide, Watch,
    Zone,
};

const EVOLUTION_TARGET: u32 = 701;
const EVOLUTION_WATCHER: u32 = 702;
const EVOLVE_ALL_SPELL: u32 = 703;
const ATTACK_WATCHER: u32 = 704;
const HAND_EVOLUTION_WATCHER: u32 = 705;
const HAND_ONLY_SPELLBOOST: u32 = 706;
const RETURN_HAND_TO_DECK: u32 = 707;
const HAND_SPELLBOOST_WATCHER: u32 = 708;
const BOOSTING_SPELL: u32 = 709;

fn evolution_db() -> CardDb {
    let mut db = db();
    db.insert(CardDef {
        id: CardId::new(EVOLUTION_TARGET),
        name: "evolution target".to_string(),
        kind: CardKind::Follower,
        cost: 2,
        atk: 2,
        life: 2,
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(EVOLUTION_WATCHER),
        name: "evolution watcher".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Watch::on(Event::Evolved {
                kind: EvolutionKind::Either,
                method: EvolutionMethod::Points,
            })
            .by(Actor::Ally)
            .kind(CardKind::Follower),
            Effect::Damage(EffectTarget::EnemyLeader, 5.into()),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(EVOLVE_ALL_SPELL),
        name: "evolve all spell".to_string(),
        kind: CardKind::Spell,
        cost: 0,
        abilities: vec![Ability::new(
            Trigger::Spell,
            Effect::EvolveTargets(EffectTarget::AllyUnevolvedFollowers, EvolveKind::Evolve),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(HAND_EVOLUTION_WATCHER),
        name: "hand evolution watcher".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Watch::on(Event::Evolved {
                kind: EvolutionKind::Either,
                method: EvolutionMethod::Points,
            })
            .by(Actor::Ally)
            .at(Zone::HAND)
            .kind(CardKind::Follower),
            Effect::Damage(EffectTarget::EnemyLeader, 5.into()),
        )],
        ..Default::default()
    });
    db
}

#[test]
fn an_evolution_method_watch_distinguishes_points_and_effect() {
    let db = evolution_db();

    // 効果による進化では、ポイントを使った進化を見張る能力は働かない。
    let mut game = build_game(&db, [deck(1, 20), deck(1, 20)], 1);
    let me = player_mut(&mut game, Seat::First);
    me.max_pp = 10;
    me.pp = 10;
    me.hand = vec![make_hand_card(1200, EVOLVE_ALL_SPELL)];
    me.board = vec![
        make_unit(
            1100,
            EVOLUTION_TARGET,
            CardKind::Follower,
            2,
            2,
            Keywords::NONE,
            0,
        ),
        make_unit(
            1101,
            EVOLUTION_WATCHER,
            CardKind::Follower,
            1,
            1,
            Keywords::NONE,
            0,
        ),
    ];
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        game.players[Seat::First.index()].board[0].evolution,
        Evolution::Evolved
    );
    assert_eq!(
        game.players[Seat::Second.index()].life,
        20,
        "effect evolution does not match a points watch"
    );

    // EPを使った進化では働く。
    let mut game = build_game(&db, [deck(1, 20), deck(1, 20)], 1);
    let me = player_mut(&mut game, Seat::First);
    me.turns_taken = 5;
    me.ep = 2;
    me.board = vec![
        make_unit(
            1200,
            EVOLUTION_TARGET,
            CardKind::Follower,
            2,
            2,
            Keywords::NONE,
            0,
        ),
        make_unit(
            1201,
            EVOLUTION_WATCHER,
            CardKind::Follower,
            1,
            1,
            Keywords::NONE,
            0,
        ),
    ];
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(game.players[Seat::Second.index()].life, 15);
}

/// EP・SEPによる進化を見張る手札の能力は、効果による進化では働かない。
#[test]
fn a_hand_evolution_watch_distinguishes_points_and_effect() {
    let db = evolution_db();

    // 効果による進化では、ポイントを使った進化を見張る手札の能力は働かない。
    let mut game = build_game(&db, [deck(1, 20), deck(1, 20)], 1);
    let me = player_mut(&mut game, Seat::First);
    me.max_pp = 10;
    me.pp = 10;
    me.hand = vec![
        make_hand_card(1200, EVOLVE_ALL_SPELL),
        make_hand_card(1201, HAND_EVOLUTION_WATCHER),
    ];
    me.board = vec![make_unit(
        1100,
        EVOLUTION_TARGET,
        CardKind::Follower,
        2,
        2,
        Keywords::NONE,
        0,
    )];
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        game.players[Seat::First.index()].board[0].evolution,
        Evolution::Evolved
    );
    assert_eq!(
        game.players[Seat::Second.index()].life,
        20,
        "effect evolution does not match a points watch in hand"
    );

    // EPを使った進化では働く。
    let mut game = build_game(&db, [deck(1, 20), deck(1, 20)], 1);
    let me = player_mut(&mut game, Seat::First);
    me.turns_taken = 5;
    me.ep = 2;
    me.hand = vec![make_hand_card(1200, HAND_EVOLUTION_WATCHER)];
    me.board = vec![make_unit(
        1300,
        EVOLUTION_TARGET,
        CardKind::Follower,
        2,
        2,
        Keywords::NONE,
        0,
    )];
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(game.players[Seat::Second.index()].life, 15);
}

/// 手札だけの【スペルブースト時】は、積んだ後にデッキへ戻ったカードでは働かない。
#[test]
fn a_hand_only_spellboost_watch_does_not_work_from_the_deck() {
    let mut db = db();
    db.insert(CardDef {
        id: CardId::new(RETURN_HAND_TO_DECK),
        name: "return hand to deck".to_string(),
        kind: CardKind::Spell,
        cost: 0,
        abilities: vec![Ability::new(Trigger::Spell, Effect::HandAllToDeck)],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(HAND_ONLY_SPELLBOOST),
        name: "hand only spellboost".to_string(),
        kind: CardKind::Spell,
        cost: 9,
        abilities: vec![Ability::new(
            Watch::on(Event::Spellboosted).at(Zone::HAND),
            Effect::Damage(EffectTarget::EnemyLeader, 3.into()),
        )],
        ..Default::default()
    });
    let mut game = build_game(&db, [deck(1, 20), deck(1, 20)], 1);
    let me = player_mut(&mut game, Seat::First);
    me.max_pp = 10;
    me.pp = 10;
    me.hand = vec![
        make_hand_card(1200, RETURN_HAND_TO_DECK),
        make_hand_card(1201, HAND_ONLY_SPELLBOOST),
    ];
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(
        game.players[Seat::First.index()]
            .deck
            .iter()
            .any(|c| c.card() == CardId::new(HAND_ONLY_SPELLBOOST)),
        "the boosted card moved to the deck"
    );
    assert_eq!(
        game.players[Seat::Second.index()].life,
        20,
        "a hand-only spellboost watch does not work from the deck"
    );
}

/// 手札だけで働く【スペルブースト時】も自身のXの増加分を読む。このカードはXを増やさないので、増加分に2を書き込む。
#[test]
fn a_narrowed_spellboost_watch_reads_this_cards_raised_x() {
    let mut db = db();
    db.insert(CardDef {
        id: CardId::new(HAND_SPELLBOOST_WATCHER),
        name: "hand spellboost count watcher".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Watch::on(Event::Spellboosted).at(Zone::HAND),
            Effect::If(
                Cond::XRaisedAtLeast(2),
                Box::new(Effect::Damage(EffectTarget::EnemyLeader, 4.into())),
            ),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(BOOSTING_SPELL),
        name: "boosting spell".to_string(),
        kind: CardKind::Spell,
        cost: 0,
        abilities: vec![Ability::new(
            Trigger::Spell,
            Effect::Spellboost(EffectTarget::AllyHandCards, 1.into()),
        )],
        ..Default::default()
    });
    let mut game = build_game(&db, [deck(1, 20), deck(1, 20)], 1);
    let me = player_mut(&mut game, Seat::First);
    me.max_pp = 10;
    me.pp = 10;
    me.hand = vec![
        make_hand_card(1200, BOOSTING_SPELL),
        make_hand_card(1201, HAND_SPELLBOOST_WATCHER),
    ];
    me.hand[1].state_mut().x_raised = 2;
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        game.players[Seat::Second.index()].life,
        12,
        "two spellboosts each deal 4 damage"
    );
}

fn attack_db() -> CardDb {
    let mut db = db();
    db.insert(CardDef {
        id: CardId::new(ATTACK_WATCHER),
        name: "attack target watcher".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 2,
        abilities: vec![Ability::new(
            Watch::on(Event::Attacked {
                target: AttackTargetKind::Leader,
            })
            .by(Actor::Ally)
            .kind(CardKind::Follower),
            Effect::Damage(EffectTarget::EnemyLeader, 5.into()),
        )],
        ..Default::default()
    });
    db
}

#[test]
fn an_attack_target_watch_distinguishes_leader_and_follower() {
    let db = attack_db();

    // リーダーへの攻撃を見張る能力は、フォロワーへの攻撃では働かない。
    let mut game = build_game(&db, [deck(1, 20), deck(1, 20)], 1);
    player_mut(&mut game, Seat::First).board = vec![make_unit(
        1300,
        ATTACK_WATCHER,
        CardKind::Follower,
        1,
        2,
        Keywords::NONE,
        0,
    )];
    player_mut(&mut game, Seat::Second).board = vec![make_unit(
        1301,
        2,
        CardKind::Follower,
        2,
        2,
        Keywords::NONE,
        0,
    )];
    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Follower(0),
        },
    )
    .unwrap();
    assert_eq!(
        game.players[Seat::Second.index()].life,
        20,
        "a follower attack does not match a leader watch"
    );

    // リーダーへの攻撃では能力の5ダメージと攻撃の1ダメージが入る。
    let mut game = build_game(&db, [deck(1, 20), deck(1, 20)], 1);
    player_mut(&mut game, Seat::First).board = vec![make_unit(
        1400,
        ATTACK_WATCHER,
        CardKind::Follower,
        1,
        2,
        Keywords::NONE,
        0,
    )];
    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Leader,
        },
    )
    .unwrap();
    assert_eq!(game.players[Seat::Second.index()].life, 14);
}

/// 本人のいない出来事では `Actor::Nobody`、いる出来事では `Actor::This` が既定。
#[test]
fn the_default_actor_follows_whether_the_event_has_an_actor() {
    let events = [
        (Event::Entered, true),
        (Event::DirectSummoned, true),
        (Event::Played, true),
        (Event::PlayedOrFused, true),
        (Event::Fused, false),
        (
            Event::Evolved {
                kind: EvolutionKind::Either,
                method: EvolutionMethod::Either,
            },
            true,
        ),
        (
            Event::Attacked {
                target: AttackTargetKind::Either,
            },
            true,
        ),
        (Event::Clashed, true),
        (Event::Destroyed, true),
        (Event::Left, false),
        (Event::Banished, true),
        (Event::SurvivedDamage, true),
        (Event::LifeLowered, true),
        (Event::StatRaised, true),
        (Event::LeaderHealed, false),
        (Event::Drawn, true),
        (Event::Discarded, true),
        (Event::Spellboosted, true),
        (Event::EarthRite, false),
        (Event::Engaged, false),
        (Event::CrestGained, true),
        (Event::TurnStart(TurnSide::Own), false),
        (Event::TurnEnd(TurnSide::Own), false),
    ];
    for (event, has_actor) in events {
        assert_eq!(event.has_actor(), has_actor, "{event:?}");
        let expected = if has_actor {
            Actor::This
        } else {
            Actor::Nobody
        };
        assert_eq!(Watch::on(event).actor, expected, "{event:?}");
    }
}
