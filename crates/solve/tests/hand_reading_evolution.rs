//! 進化したフォロワー自身の能力が相手の手札の中身を読むとき（(card:10502120) の【進化時】の条件の形）、
//! その能力が働く進化だけを、相手の手札で結果が決まる分岐として解に含めないことを、進化の種類と方法ごとに確かめる。

mod common;

use cardsim_core::effect::Target as EffectTarget;
use cardsim_core::{
    Ability, Actor, CardDb, CardDef, CardId, CardKind, Cond, Effect, EvolutionKind,
    EvolutionMethod, Keywords, Seat, Tribes, Watch, Zone,
};
use cardsim_solve::{Answer, solve};

use common::*;

const SUPER_ONLY: u32 = 999_101;
const POINTS_ONLY: u32 = 999_102;
const EFFECT_ONLY: u32 = 999_103;
const GRANTED_TRIBE_ONLY: u32 = 999_104;

fn test_db() -> CardDb {
    let mut db = common::db();
    let hidden = || {
        Effect::If(
            Cond::HandTopOriginalCostsExceed(1),
            Box::new(Effect::Damage(EffectTarget::EnemyLeader, 20.into())),
        )
    };
    let card = |id: u32, name: &str, watch: Watch| CardDef {
        id: CardId::new(id),
        name: name.to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![
            Ability::new(watch, hidden()),
            Ability::new(
                cardsim_core::Trigger::Evolve,
                Effect::Damage(EffectTarget::EnemyLeader, 20.into()),
            ),
        ],
        ..Default::default()
    };
    db.insert(card(
        SUPER_ONLY,
        "solve super only reader",
        Watch::on(cardsim_core::effect::Event::Evolved {
            kind: EvolutionKind::SuperEvolved,
            method: EvolutionMethod::Either,
        })
        .by(Actor::This)
        .at(Zone::FIELD)
        .kind(CardKind::Follower),
    ));
    db.insert(card(
        POINTS_ONLY,
        "solve points only reader",
        Watch::on(cardsim_core::effect::Event::Evolved {
            kind: EvolutionKind::Either,
            method: EvolutionMethod::Points,
        })
        .by(Actor::This)
        .at(Zone::FIELD)
        .kind(CardKind::Follower),
    ));
    db.insert(card(
        EFFECT_ONLY,
        "solve effect only reader",
        Watch::on(cardsim_core::effect::Event::Evolved {
            kind: EvolutionKind::Either,
            method: EvolutionMethod::Effect,
        })
        .by(Actor::This)
        .at(Zone::FIELD)
        .kind(CardKind::Follower),
    ));
    db.insert(card(
        GRANTED_TRIBE_ONLY,
        "solve granted tribe reader",
        Watch::on(cardsim_core::effect::Event::Evolved {
            kind: EvolutionKind::Either,
            method: EvolutionMethod::Either,
        })
        .by(Actor::This)
        .at(Zone::FIELD)
        .kind(CardKind::Follower)
        .tribe(Tribes::DEPARTED),
    ));
    db
}

fn position(db: &CardDb, seed: u64, card: u32, ep: u8, sep: u8) -> cardsim_core::Game {
    let mut game = base_game(db, seed);
    game.turn = 7;
    set_hand(&mut game, Seat::First, &[BATTLE_MERCHANT]);
    set_hand(&mut game, Seat::Second, &[FAIRY]);
    set_board(
        &mut game,
        Seat::First,
        &[(card, 1, 1, Keywords::NONE, 0, cardsim_core::Tribes::NONE)],
    );
    set_life(&mut game, Seat::First, 20);
    set_life(&mut game, Seat::Second, 20);
    game.players[Seat::First.index()].pp = 0;
    game.players[Seat::First.index()].turns_taken = 8;
    set_ep(&mut game, Seat::First, ep, sep);
    game
}

#[test]
fn a_reading_evolution_is_hidden_only_for_the_evolutions_it_fires_on() {
    let db = test_db();

    // 超進化で働く能力が相手の手札を読んで20ダメージを決めるので、SEPで超進化して勝つ手は解に含めない。
    let game = position(&db, 1, SUPER_ONLY, 0, 1);
    let solution = solve(&db, &own(&game), |_| true).expect("supported");
    assert!(
        matches!(
            solution.answer,
            Answer::NoWin {
                hidden_branches: true
            }
        ),
        "super evolution reads the enemy hand: {:?}",
        solution.answer
    );
    // EPでの進化では手札を読む能力は働かないので、【進化時】で勝つ手を解に含める。
    let game = position(&db, 2, SUPER_ONLY, 1, 0);
    let solution = solve(&db, &own(&game), |_| true).expect("supported");
    assert!(
        matches!(solution.answer, Answer::Found(_)),
        "normal evolution does not fire the super-only watch: {:?}",
        solution.answer
    );

    // EP・SEPのどちらでも手札を読む能力が働くため、どちらで勝つ手も解に含めない。
    for (seed, ep, sep) in [(3, 1, 0), (4, 0, 1)] {
        let game = position(&db, seed, POINTS_ONLY, ep, sep);
        let solution = solve(&db, &own(&game), |_| true).expect("supported");
        assert!(
            matches!(
                solution.answer,
                Answer::NoWin {
                    hidden_branches: true
                }
            ),
            "points evolution reads the enemy hand (ep={ep}, sep={sep}): {:?}",
            solution.answer
        );
    }

    // 効果で進化したときにだけ手札を読むので、EPで進化して勝つ手は解に含める。
    let game = position(&db, 5, EFFECT_ONLY, 1, 0);
    let solution = solve(&db, &own(&game), |_| true).expect("supported");
    assert!(
        matches!(solution.answer, Answer::Found(_)),
        "EP evolution does not fire the effect-only watch: {:?}",
        solution.answer
    );
}

/// 付与されたタイプで絞った自身の進化の能力が相手の手札を読むなら、EP・SEPの進化は達成と数えない。
#[test]
fn a_reading_evolution_sees_a_granted_tribe() {
    let db = test_db();
    for (seed, ep, sep) in [(6, 1, 0), (7, 0, 1)] {
        let mut game = position(&db, seed, GRANTED_TRIBE_ONLY, ep, sep);
        game.players[Seat::First.index()].board[0].tribes = game.players[Seat::First.index()].board
            [0]
        .tribes
        .union(Tribes::DEPARTED);
        let solution = solve(&db, &own(&game), |_| true).expect("supported");
        assert!(
            matches!(
                solution.answer,
                Answer::NoWin {
                    hidden_branches: true
                }
            ),
            "the granted tribe fires the hidden watch (ep={ep}, sep={sep}): {:?}",
            solution.answer
        );
    }
}
