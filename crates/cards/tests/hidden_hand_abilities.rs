//! 中身の無い手札の能力は働かせない。
//! 省略しても対局の結果が変わらないよう、手札で働く能力は自身のカードだけを変え、乱数を使わないことを全リビジョンのスクリプトで確かめる。
//!
//! 自身が捨てられたときの能力は除く。中身の無い札を捨てる手はそこで止まるため。

use cardsim_cards::{card_db, card_db_at, card_id_table, last_serial};
use cardsim_core::effect::{Event, Target as EffectTarget};
use cardsim_core::{
    Ability, Actor, CardDb, CardDef, CardId, CardKind, Effect, Trigger, Watch, Zone,
};
use cardsim_loadout::Environment;

/// 自身のカードだけを変えて乱数を使わない効果か、内側の効果に処理を委ねる効果か。
fn is_harmless(effect: &Effect) -> bool {
    match effect {
        Effect::Seq(_) | Effect::If(..) | Effect::IfElse(..) | Effect::Afterwards(_) => true,
        Effect::ModifyCost(target, _)
        | Effect::ModifyCostUntilEndOfTurn(target, _)
        | Effect::SetCost(target, _)
        | Effect::SetCostUntilEndOfTurn(target, _)
        | Effect::Buff(target, ..)
        | Effect::SwapStats(target)
        | Effect::Grant(target, _) => *target == EffectTarget::This,
        Effect::TransformThis(_) | Effect::RaiseX(_) => true,
        _ => false,
    }
}

fn every_part_is_harmless(effect: &Effect) -> bool {
    is_harmless(effect) && effect.nested().into_iter().all(every_part_is_harmless)
}

/// 前提を破る能力の一覧と、検査した手札の能力の数。
fn violations(db: &CardDb) -> (Vec<String>, usize) {
    let mut bad = Vec::new();
    let mut checked = 0;
    for def in db.iter() {
        for ability in &def.abilities {
            let Trigger::On(watch) = ability.trigger else {
                continue;
            };
            let discarded = watch.event == Event::Discarded && watch.actor == Actor::This;
            if !watch.zone.contains(Zone::HAND) || discarded {
                continue;
            }
            checked += 1;
            if !every_part_is_harmless(&ability.effect) {
                bad.push(format!("card {}: {:?}", def.id.raw(), ability.effect));
            }
        }
    }
    (bad, checked)
}

#[test]
fn abilities_that_work_in_the_hand_change_only_their_own_card() {
    let (bad, checked) = violations(&card_db());
    assert!(bad.is_empty(), "current scripts: {bad:#?}");
    assert!(checked >= 30, "hand abilities checked: {checked}");

    let table = card_id_table();
    for card_set in 1..=table.latest_card_set() {
        for revision in 0..=last_serial(cardsim_core::CardSet::new(card_set)) {
            let db = card_db_at(Some(Environment::new(card_set, revision)), &table)
                .unwrap_or_else(|error| panic!("environment {card_set}.{revision}: {error}"));
            let (bad, _) = violations(&db);
            assert!(
                bad.is_empty(),
                "environment {card_set}.{revision}: {bad:#?}"
            );
        }
    }
}

/// 指定した能力だけを持つカードで違反を検出するか確かめる。
fn violations_of(watch: Watch, effect: Effect) -> Vec<String> {
    let mut db = CardDb::new();
    db.insert(CardDef {
        id: CardId::new(1),
        name: "test".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        abilities: vec![Ability::new(watch, effect)],
        ..Default::default()
    });
    violations(&db).0
}

#[test]
fn a_hand_ability_that_reaches_beyond_its_own_card_is_reported() {
    let in_hand = Watch::on(Event::Drawn).at(Zone::HAND);
    for bad in [
        Effect::Draw(1.into()),
        Effect::Buff(EffectTarget::AllyFollowers, 1, 1),
        Effect::Seq(vec![
            Effect::ModifyCost(EffectTarget::This, -1),
            Effect::Damage(EffectTarget::EnemyLeader, 1.into()),
        ]),
    ] {
        assert_eq!(violations_of(in_hand, bad.clone()).len(), 1, "{bad:?}");
    }
    let drawn = Effect::ModifyCost(EffectTarget::This, -1);
    assert!(violations_of(in_hand, drawn).is_empty());
    // 「その後、」の中身も調べる。
    let later = Effect::Afterwards(Box::new(Effect::Draw(1.into())));
    assert_eq!(violations_of(in_hand, later).len(), 1);
}
