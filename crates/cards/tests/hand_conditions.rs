//! 手札で働く能力の条件を全リビジョンのスクリプトで確かめる。
//!
//! 手札の能力をまとめて処理待ちに積む場合は、処理の順番が来てから個々の能力の条件を判定する。
//! 誘発能力の条件は契機の時点で決まる [rule:resolve.condition-at-event]。
//! そのため、判定までに結果が変わりうる条件を「その後、」の外に置けない。
//! 捨てられたときとターン終了時の能力は、契機の時点で条件を決めて積むので対象にしない。

use cardsim_cards::{card_db, card_db_at, card_id_table, last_serial};
use cardsim_core::effect::Event;
use cardsim_core::{Ability, CardDb, CardDef, CardId, CardKind, Cond, Effect, Watch, Zone};
use cardsim_loadout::Environment;

/// 最新のスクリプトと各弾の全リビジョンで `find` が違反を返さないことを確かめる。
fn assert_none_in_every_revision(find: &dyn Fn(&CardDb) -> Vec<String>) {
    let bad = find(&card_db());
    assert!(bad.is_empty(), "current scripts: {bad:#?}");

    let table = card_id_table();
    let mut loaded = 0;
    for card_set in 1..=table.latest_card_set() {
        for revision in 0..=last_serial(cardsim_core::CardSet::new(card_set)) {
            let db = card_db_at(Some(Environment::new(card_set, revision)), &table)
                .unwrap_or_else(|error| panic!("environment {card_set}.{revision}: {error}"));
            let bad = find(&db);
            assert!(
                bad.is_empty(),
                "environment {card_set}.{revision}: {bad:#?}"
            );
            loaded += 1;
        }
    }
    assert!(loaded >= 19, "environment/revision pairs: {loaded}");
}

/// 手札の能力をまとめて処理待ちに積むか。
fn opens_in_turn(ability: &Ability) -> bool {
    ability.trigger.watch().is_some_and(|watch| {
        watch.zone.contains(Zone::HAND)
            && watch.event != Event::Discarded
            && !matches!(watch.event, Event::TurnEnd(_))
    })
}

/// まとめて処理待ちに積む手札の能力のうち、契機の時点で判定すべき条件を持つものを報告する。
fn conditions_read_too_late(db: &CardDb) -> Vec<String> {
    let mut bad = Vec::new();
    for def in db.iter() {
        for (index, ability) in def.card_abilities() {
            if !opens_in_turn(ability) {
                continue;
            }
            let conds = ability.effect.settled_conds();
            if !conds.is_empty() {
                bad.push(format!("card {}: ability {index} {conds:?}", def.id.raw()));
            }
        }
    }
    bad
}

#[test]
fn no_hand_ability_reads_a_condition_later_than_its_event() {
    let db = card_db();
    let opened = db
        .iter()
        .flat_map(CardDef::card_abilities)
        .filter(|(_, ability)| opens_in_turn(ability))
        .count();
    assert!(opened > 0, "the scripts have hand abilities");
    assert_none_in_every_revision(&conditions_read_too_late);
}

#[test]
fn a_hand_ability_with_a_condition_is_reported() {
    let report = |id: u32, watch: Watch, effect: Effect| {
        let mut db = CardDb::new();
        db.insert(CardDef {
            id: CardId::new(id),
            kind: CardKind::Follower,
            abilities: vec![Ability::new(watch, effect)],
            ..Default::default()
        });
        conditions_read_too_late(&db).len()
    };
    let when = |cond: Cond| Effect::If(cond, Box::new(Effect::Seq(Vec::new())));
    let drawn = Watch::on(Event::Drawn).at(Zone::HAND);
    assert_eq!(report(1, drawn, when(Cond::HandCountAtLeast(1))), 1);
    assert_eq!(report(1, drawn, when(Cond::XRaisedAtLeast(5))), 1);
    assert_eq!(
        report(
            1,
            drawn,
            Effect::Afterwards(Box::new(when(Cond::HandCountAtLeast(1))))
        ),
        0
    );
    assert_eq!(
        report(
            1,
            Watch::on(Event::Discarded).at(Zone::HAND),
            when(Cond::HandCountAtLeast(1))
        ),
        0
    );
}
