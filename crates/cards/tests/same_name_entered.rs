//! 場に出た同名カードを数えるための前提を全リビジョンのスクリプトで確かめる。
//!
//! カードIDで同名かどうかを判定し、能力を持つカード自身が同名で場に残っていれば1枚引く [rule:count.same-name-entered]。
//! 自身の分を引いてよいのは、カード自身が場に出たときにしかこの数を読まないため。
//! 変身後のカードは場に出た枚数に含まれず、ほかの契機で自身の分を引くと1枚少なくなる [rule:transform.no-enter]。
//!
//! `Effect` にケースを追加しても検査から漏れないように、能力の `Debug` 出力から値・条件の名前とカードIDを探す。

use cardsim_cards::{card_db, card_db_at, card_id_table, last_serial};
use cardsim_core::effect::{Event, FaithGain};
use cardsim_core::{
    Ability, Actor, CardDb, CardDef, CardId, CardKind, Cond, Effect, Trigger, Value, Watch,
};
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

/// 値か条件で同名カードの数を読む能力か。
fn reads_the_count(ability: &Ability) -> bool {
    format!("{ability:?}").contains("EnteredThisBattleNamed")
}

/// 自身が場に出たとき以外に同名カードの数を読む能力。
fn read_at_another_timing(db: &CardDb) -> Vec<String> {
    let mut bad = Vec::new();
    for def in db.iter() {
        for ability in def
            .abilities
            .iter()
            .filter(|ability| reads_the_count(ability))
        {
            let own_entry = match ability.trigger {
                Trigger::Fanfare => true,
                Trigger::On(watch) => watch.event == Event::Entered && watch.actor == Actor::This,
                _ => false,
            };
            if !own_entry {
                bad.push(format!("card {}: {:?}", def.id.raw(), ability.trigger));
            }
        }
    }
    bad
}

/// この検査が落ちたら、`source` の分を引いてよいか、場で行を表示すべきかを考え直す。
#[test]
fn only_abilities_of_the_entering_card_read_the_same_name_count() {
    let db = card_db();
    let readers = db
        .iter()
        .flat_map(|def| &def.abilities)
        .filter(|ability| reads_the_count(ability))
        .count();
    assert!(readers >= 2, "abilities reading the count: {readers}");
    assert_none_in_every_revision(&read_at_another_timing);
}

#[test]
fn a_same_name_count_read_at_another_timing_is_reported() {
    let count = || Value::EnteredThisBattleNamed(CardId::new(1));
    let draw = || Effect::Draw(count());
    let conditional = || {
        Effect::If(
            Cond::EnteredThisBattleNamedAtLeast(CardId::new(1), 1),
            Box::new(Effect::Draw(Value::Const(1))),
        )
    };
    let report = |ability: Ability| {
        let mut db = CardDb::new();
        db.insert(CardDef {
            id: CardId::new(1),
            kind: CardKind::Follower,
            abilities: vec![ability],
            ..Default::default()
        });
        read_at_another_timing(&db).len()
    };
    let entered = Watch::on(Event::Entered);
    assert_eq!(report(Ability::new(Trigger::Fanfare, draw())), 0);
    assert_eq!(report(Ability::new(entered, conditional())), 0);
    for trigger in [
        Trigger::from(entered.by(Actor::OtherAlly)),
        Trigger::from(entered.by(Actor::Ally)),
        Trigger::last_words(),
        Trigger::Evolve,
    ] {
        assert_eq!(report(Ability::new(trigger, draw())), 1, "{trigger:?}");
        assert_eq!(
            report(Ability::new(trigger, conditional())),
            1,
            "{trigger:?}"
        );
    }
}

/// スクリプトが指すカードIDのうち、カード定義のIDでないもの（印刷だけのIDか表に無いID）。
fn ids_without_a_definition(db: &CardDb) -> Vec<String> {
    let table = card_id_table();
    let mut bad = Vec::new();
    for def in db.iter() {
        let debug = format!("{:?}", def.abilities);
        // 場に出ると信仰値が上がるカード。
        let faith = match def.faith.map(|faith| faith.gain) {
            Some(FaithGain::CardEntered(card)) => Some(card.raw()),
            _ => None,
        };
        for id in card_ids(&debug).into_iter().chain(faith) {
            if !table.contains(CardId::new(id)) {
                bad.push(format!("card {}: refers to {id}", def.id.raw()));
            }
        }
    }
    bad
}

/// `Debug` 出力の中の `CardId(n)` の番号。
fn card_ids(debug: &str) -> Vec<u32> {
    debug
        .split("CardId(")
        .skip(1)
        .filter_map(|rest| rest.split_once(')'))
        .filter_map(|(id, _)| id.parse().ok())
        .collect()
}

/// 同名カードを数える能力も、カードを作る・場に出す・変身させる能力も、再録の印刷IDではなく原書のIDを参照する [fact:card-id.same-name]。
#[test]
fn every_card_id_in_a_script_is_a_card_definition() {
    assert_none_in_every_revision(&ids_without_a_definition);
}

#[test]
fn a_printing_id_in_a_script_is_reported() {
    let table = card_id_table();
    let printing = table
        .printings()
        .find(|printing| printing.id != printing.card.raw())
        .expect("the table has a reprint");
    for effect in [
        Effect::Summon(CardId::new(printing.id), Value::Const(1)),
        Effect::Draw(Value::EnteredThisBattleNamed(CardId::new(printing.id))),
    ] {
        let mut db = CardDb::new();
        db.insert(CardDef {
            id: printing.card,
            kind: CardKind::Spell,
            abilities: vec![Ability::new(Trigger::Spell, effect.clone())],
            ..Default::default()
        });
        assert_eq!(ids_without_a_definition(&db).len(), 1, "{effect:?}");
    }
}
