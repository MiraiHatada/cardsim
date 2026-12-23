//! 各リビジョンで付与が対象の区分に対応しているかを確かめる。
//!
//! 区分は `Target` のケースだけで決まり、`Chosen` などが実際に指すカードは検査しない。
//! 場のカードに書き換えを付与するときは、実行時に `debug_assert!` でフォロワーかどうかを確かめる。

use cardsim_cards::{card_db, card_db_at, card_id_table, last_serial};
use cardsim_core::effect::Target;
use cardsim_core::{
    Ability, CardDb, CardDef, CardId, CardKind, Effect, GrantReceiver, GrantShape, Keywords,
    Rewrite, Tribes, Trigger, Until,
};
use cardsim_loadout::Environment;

mod common;

/// 未対応の付与を `カードID: 効果` の形で返す。
fn unsupported_grants(db: &CardDb) -> Vec<String> {
    let mut out = Vec::new();
    for def in db.iter() {
        for ability in &def.abilities {
            walk(&ability.effect, def.id, &mut out);
        }
    }
    out
}

/// 常時の書き換えを写した印。付与では `Rewrite` で書き、`keywords` に直接入れない。
const REWRITE_MARKS: Keywords = Keywords::DOUBLE_ATTACK
    .union(Keywords::TRIPLE_ATTACK)
    .union(Keywords::CANNOT_ATTACK)
    .union(Keywords::INDESTRUCTIBLE)
    .union(Keywords::IGNORE_WARD)
    .union(Keywords::BANISH_ON_LEAVE)
    .union(Keywords::DAMAGE_CAP_3)
    .union(Keywords::CHOICE_LOCK)
    .union(Keywords::CANNOT_ATTACK_WITHOUT_OVERFLOW);

fn walk(effect: &Effect, card: CardId, out: &mut Vec<String>) {
    if let Effect::Grant(to, gift) = effect {
        let receiver = to.grant_receiver();
        let marks_as_keywords = gift.keywords.without(REWRITE_MARKS) != gift.keywords;
        if effect.grant_shape(receiver).is_none() || marks_as_keywords {
            out.push(format!("{}: {effect:?}", card.raw()));
        }
    }
    for inner in effect.nested() {
        walk(inner, card, out);
    }
}

/// 今のカードとすべてのリビジョンで、`find` が返す違反が無いことを確かめる。
fn assert_none_in_every_revision(find: fn(&CardDb) -> Vec<String>) {
    let current = card_db();
    let bad = find(&current);
    assert!(bad.is_empty(), "current scripts: {bad:#?}");

    let table = card_id_table();
    let latest = table.latest_card_set();
    let mut loaded = 0;
    for card_set in 1..=latest {
        for revision in 0..=last_serial(cardsim_core::CardSet::new(card_set)) {
            let environment = Environment::new(card_set, revision);
            let db = card_db_at(Some(environment), &table)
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

/// 各リビジョンのカードに `grant_shape` で写せない付与がないことを確かめる。
#[test]
fn every_grant_fits_the_mapping_table() {
    assert_none_in_every_revision(unsupported_grants);
}

/// 「信仰値を-Nして、」の続きの外で信仰に持たせる効果を `カードID: 効果` の形で返す。
/// 続きの中なら、払えた時点で紐づく信仰がある [rule:faith.spend] [rule:faith.linked-absent]。
fn unpaid_faith_grants(db: &CardDb) -> Vec<String> {
    fn walk_paid(effect: &Effect, card: CardId, paid: bool, out: &mut Vec<String>) {
        let to_faith = matches!(
            effect,
            Effect::GrantFaith(_) | Effect::Grant(Target::LinkedFaith, _)
        );
        if to_faith && !paid {
            out.push(format!("{}: {effect:?}", card.raw()));
        }
        let paid = paid || matches!(effect, Effect::PayFaith { .. });
        for inner in effect.nested() {
            walk_paid(inner, card, paid, out);
        }
    }
    let mut out = Vec::new();
    for def in db.iter() {
        for ability in &def.abilities {
            walk_paid(&ability.effect, def.id, false, &mut out);
        }
    }
    out
}

/// 信仰に持たせる効果は、どれも信仰値を払った後にある。
/// 払わずに持たせるカードが来たら、紐づく信仰が無い側の扱いを確かめ直す。
#[test]
fn every_faith_grant_follows_a_faith_payment() {
    assert_none_in_every_revision(unpaid_faith_grants);
}

/// 払わずに信仰に持たせる効果は報告される。
#[test]
fn an_unpaid_faith_grant_is_reported() {
    let mut db = CardDb::new();
    let paid = Effect::PayFaith {
        cost: 10,
        then: Box::new(Effect::Grant(
            Target::LinkedFaith,
            Rewrite::ModeCountPlus(1).into(),
        )),
    };
    let unpaid = Effect::Grant(Target::LinkedFaith, Rewrite::ModeCountPlus(1).into());
    for (id, effect) in [(1, paid), (2, unpaid), (3, Effect::GrantFaith(1))] {
        db.insert(CardDef {
            id: CardId::new(id),
            name: format!("faith grant {id}"),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![Ability::new(Trigger::Spell, effect)],
            ..Default::default()
        });
    }
    let bad = unpaid_faith_grants(&db);
    assert_eq!(bad.len(), 2, "{bad:?}");
    assert!(
        bad[0].starts_with("2: ") && bad[1].starts_with("3: "),
        "{bad:?}"
    );
}

/// リーダーへの攻撃制限の付与を未対応として報告する。
#[test]
fn an_unsupported_leader_rewrite_is_reported() {
    let mut db = CardDb::new();
    db.insert(CardDef {
        id: CardId::new(1),
        name: "unsupported leader rewrite".to_string(),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![Ability::new(
            Trigger::Spell,
            Effect::Grant(Target::OwnLeader, Rewrite::CannotAttack.into()),
        )],
        ..Default::default()
    });
    let bad = unsupported_grants(&db);
    assert_eq!(bad.len(), 1);
    assert!(bad[0].contains("CannotAttack"), "{bad:?}");
}

/// フォロワーとリーダーの両方を対象とする付与を未対応として報告する。
#[test]
fn a_grant_to_followers_and_leader_is_reported() {
    let mut db = CardDb::new();
    db.insert(CardDef {
        id: CardId::new(1),
        name: "mixed grant".to_string(),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![Ability::new(
            Trigger::Spell,
            Effect::Grant(Target::AllyFollowersAndLeader, Keywords::BARRIER.into()),
        )],
        ..Default::default()
    });
    let bad = unsupported_grants(&db);
    assert_eq!(bad.len(), 1, "{bad:?}");
}

/// 同じ付与に含まれるダメージの増加量は足して写す。
#[test]
fn two_damage_taken_plus_in_one_grant_add_up() {
    let effect = Effect::Grant(
        Target::EnemyLeader,
        Rewrite::DamageTakenPlus(1).and(Rewrite::DamageTakenPlus(1)),
    );
    assert_eq!(
        effect.grant_shape(GrantReceiver::Leader),
        Some(GrantShape::LeaderDamageTakenPlus(2))
    );
}

/// アミュレットだけを対象とする書き換えの付与を未対応として報告する。
#[test]
fn a_rewrite_grant_to_amulets_is_reported() {
    let mut db = CardDb::new();
    for (id, target) in [
        (1, Target::AllyAmulets),
        (2, Target::AllAmulets),
        (3, Target::AllyAmuletsOfTribe(Tribes::EARTH_SIGIL)),
    ] {
        db.insert(CardDef {
            id: CardId::new(id),
            name: format!("amulet rewrite {id}"),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![Ability::new(
                Trigger::Spell,
                Effect::Grant(target, Rewrite::CannotAttack.into()),
            )],
            ..Default::default()
        });
    }
    let bad = unsupported_grants(&db);
    assert_eq!(bad.len(), 3, "{bad:?}");
}

/// アミュレットだけを対象とするキーワードの付与は場の印に写せる。
#[test]
fn a_keyword_grant_to_amulets_still_fits_the_table() {
    let effect = Effect::Grant(Target::AllyAmulets, Keywords::WARD.into());
    assert_eq!(
        effect.grant_shape(GrantReceiver::FieldAmulets),
        Some(GrantShape::FieldKeywords(Keywords::WARD))
    );
}

/// リーダーの被ダメージを0にする書き換えは、同じ付与に2つあっても盾に写す。
#[test]
fn two_leader_shields_in_one_grant_map_to_one_shield() {
    let effect = Effect::Grant(
        Target::OwnLeader,
        Rewrite::DamageCap { at_least: 1, to: 0 }
            .and(Rewrite::DamageCap { at_least: 1, to: 0 })
            .until(Until::OpponentTurnEnd),
    );
    assert_eq!(
        effect.grant_shape(GrantReceiver::Leader),
        Some(GrantShape::LeaderShield)
    );
}

/// 信仰に付与できるのは永続の `ModeCountPlus` のみ。キーワードは付与できない。
#[test]
fn a_faith_grant_must_be_a_permanent_mode_count_rewrite() {
    let valid = Effect::Grant(Target::LinkedFaith, Rewrite::ModeCountPlus(1).into());
    assert_eq!(
        valid.grant_shape(GrantReceiver::Faith),
        Some(GrantShape::FaithRewrites)
    );
    for effect in [
        Effect::Grant(
            Target::LinkedFaith,
            Rewrite::ModeCountPlus(1).until(Until::EndOfTurn),
        ),
        Effect::Grant(
            Target::LinkedFaith,
            Rewrite::ModeCountPlus(1).until(Until::OpponentTurnEnd),
        ),
        Effect::Grant(Target::LinkedFaith, Keywords::WARD.into()),
        Effect::Grant(Target::LinkedFaith, Rewrite::CannotAttack.into()),
        Effect::Grant(
            Target::LinkedFaith,
            Keywords::WARD.and(Rewrite::ModeCountPlus(1)),
        ),
    ] {
        assert_eq!(effect.grant_shape(GrantReceiver::Faith), None, "{effect:?}");
    }
}

/// 信仰に付与できない書き換えを `unsupported_grants` が報告する。
#[test]
fn an_unsupported_faith_grant_is_reported() {
    let mut db = CardDb::new();
    db.insert(CardDef {
        id: CardId::new(1),
        name: "unsupported faith grant".to_string(),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![Ability::new(
            Trigger::Spell,
            Effect::Grant(Target::LinkedFaith, Rewrite::CannotAttack.into()),
        )],
        ..Default::default()
    });
    let bad = unsupported_grants(&db);
    assert_eq!(bad.len(), 1, "{bad:?}");
}

/// 常時の書き換えの印をキーワードとして直接与える付与は報告される（`Rewrite` で書く）。
#[test]
fn a_rewrite_mark_given_as_a_keyword_is_reported() {
    let mut db = CardDb::new();
    db.insert(CardDef {
        id: CardId::new(1),
        name: "rewrite mark as keyword".to_string(),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![Ability::new(
            Trigger::Spell,
            Effect::Grant(Target::AllyAmulets, Keywords::CANNOT_ATTACK.into()),
        )],
        ..Default::default()
    });
    let bad = unsupported_grants(&db);
    assert_eq!(bad.len(), 1, "{bad:?}");
}
