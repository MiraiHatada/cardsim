//! 場のカードもクレストも、選択肢の進み具合は1枚につき1つしか記録できない。
//!
//! `Game::option_progress` は、進み具合を記録する能力が1枚につき高々1つであることを前提とする。
//! 付与された能力の進み具合をどう表示するかは決めていないので、雛形にこうした能力が無いことも確かめる。

use cardsim_cards::{card_db, card_db_at, card_id_table, last_serial};
use cardsim_core::effect::Target as EffectTarget;
use cardsim_core::{
    Ability, AbilityHome, CardDb, CardDef, CardId, CardKind, CardSet, Effect, Trigger,
};
use cardsim_loadout::Environment;

mod common;

/// 選択肢の進み具合を記録する効果の数。入れ子の効果も数える。
fn progressing(effect: &Effect) -> usize {
    let own = usize::from(matches!(
        effect,
        Effect::InTurn(_) | Effect::NextUnusedOption(_) | Effect::RandomUnusedOption(_)
    ));
    own + effect.nested().into_iter().map(progressing).sum::<usize>()
}

/// 違反を `カードID: 内容` の形で返す。
fn violations(db: &CardDb) -> Vec<String> {
    let mut out = Vec::new();
    for def in db.iter() {
        let own: usize = def
            .card_abilities()
            .map(|(_, ability)| progressing(&ability.effect))
            .sum();
        if own > 1 {
            out.push(format!("{}: {own} abilities keep progress", def.id.raw()));
        }
        let templates: usize = def
            .abilities
            .iter()
            .filter(|ability| ability.home != AbilityHome::Card)
            .map(|ability| progressing(&ability.effect))
            .sum();
        if templates > 0 {
            out.push(format!("{}: a template keeps progress", def.id.raw()));
        }
    }
    out
}

/// 現行版と各リビジョンで、進み具合を記録する能力はカード1枚につき高々1つで、雛形には無い。
#[test]
fn every_card_keeps_at_most_one_progress() {
    let current = card_db();
    let bad = violations(&current);
    assert!(bad.is_empty(), "current scripts: {bad:#?}");
    // 該当する能力を検出できずに検査を通過していないか確かめる。
    assert!(current.iter().any(|def| {
        def.card_abilities()
            .any(|(_, a)| progressing(&a.effect) == 1)
    }));

    let table = card_id_table();
    for card_set in 1..=table.latest_card_set() {
        for revision in 0..=last_serial(CardSet::new(card_set)) {
            let environment = Environment::new(card_set, revision);
            let db = card_db_at(Some(environment), &table)
                .unwrap_or_else(|error| panic!("environment {card_set}.{revision}: {error}"));
            let bad = violations(&db);
            assert!(
                bad.is_empty(),
                "environment {card_set}.{revision}: {bad:#?}"
            );
        }
    }
}

/// 進み具合を記録する能力が1枚に2つある場合も、雛形に1つある場合も違反とする。
#[test]
fn two_progresses_and_a_progress_in_a_template_are_reported() {
    let options = || vec![Effect::Damage(EffectTarget::EnemyLeader, 1.into())];
    let violations_of = |abilities: Vec<Ability>| {
        let mut db = CardDb::new();
        db.insert(CardDef {
            id: CardId::new(1),
            name: "progress test".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            abilities,
            ..Default::default()
        });
        violations(&db)
    };
    let two = violations_of(vec![
        Ability::new(Trigger::Fanfare, Effect::InTurn(options())),
        Ability::new(
            Trigger::Fanfare,
            Effect::OncePerTurn(Box::new(Effect::NextUnusedOption(options()))),
        ),
    ]);
    assert_eq!(two.len(), 1, "{two:?}");
    let template = violations_of(vec![Ability {
        home: AbilityHome::Granted,
        ..Ability::new(Trigger::Fanfare, Effect::RandomUnusedOption(options()))
    }]);
    assert_eq!(template.len(), 1, "{template:?}");
}
