//! 【土の印】と【証拠】のテストのカード。

pub(crate) use crate::common::*;
use cardsim_core::effect::Event;
use cardsim_core::effect::Target;
use cardsim_core::{
    Ability, AbilityHome, CardDb, CardDef, CardId, CardKind, ChoiceFilter, Effect, Keywords,
    Rewrite, SigilKind, Tribes, Trigger, Watch,
};

/// 【土の印】を持つアミュレット（タイプID 8）。
pub(crate) const SIGIL_AMULET: u32 = 20;

/// 【証拠】を持つアミュレット（タイプID 21）。場で消滅したとき、持ち主のリーダーを2回復。
pub(crate) const CLUE_AMULET: u32 = 21;

/// 印を持たないアミュレット（選べる側）。
pub(crate) const PLAIN: u32 = 22;

/// 場のカード1枚を破壊する（`ChoiceFilter::BoardCard`）。
pub(crate) const BOARD_DESTROY: u32 = 23;

/// 場のカード1枚を消滅させる（`ChoiceFilter::BoardCard`）。
pub(crate) const BOARD_BANISH: u32 = 24;

/// 両方の盤面のアミュレットをすべて消滅させる。
pub(crate) const BANISH_AMULETS: u32 = 25;

/// 両方の盤面のアミュレットをすべて破壊する。
pub(crate) const DESTROY_AMULETS: u32 = 26;

/// 自分の場の証拠を1減らす。
pub(crate) const CONSUME_CLUE: u32 = 27;

/// 自分の場の証拠を2減らす。
pub(crate) const CONSUME_TWO_CLUES: u32 = 28;

/// 自分の場の証拠を2減らし、減らせたら相手のフォロワーをすべて破壊する。
pub(crate) const CONSUME_TWO_THEN_DESTROY: u32 = 29;

/// 相手のフォロワー1枚のコピーを奪う（(card:10272120) などと同じ形）。
pub(crate) const STEAL: u32 = 30;

/// 場で消滅したときに、持ち主のリーダーを2回復するフォロワー。
pub(crate) const BANISHED_FOLLOWER: u32 = 31;

/// 場を離れる代わりに消滅するうえ、場で消滅したときにリーダーを2回復するフォロワー。
pub(crate) const GHOST_WITH_TRIGGER: u32 = 32;

/// 自分の場のカード1枚に「場で消滅したとき、リーダーを3回復」を与えるスペル。
pub(crate) const GRANT_BANISHED: u32 = 33;

/// 自分の場のカード1枚を手札に戻す。
pub(crate) const RETURN_TO_HAND: u32 = 34;

/// 自分の場の土の印のアミュレット1枚を、ランダムに選んで手札に戻す。
pub(crate) const RETURN_RANDOM_SIGIL: u32 = 35;

fn spell(id: u32, effect: Effect, choose: Option<ChoiceFilter>) -> CardDef {
    let mut ability = Ability::new(Trigger::Spell, effect);
    if let Some(filter) = choose {
        ability = ability.choose(filter, 1);
    }
    CardDef {
        id: CardId::new(id),
        name: format!("sigil test {id}"),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![ability],
        ..Default::default()
    }
}

pub(crate) fn sigil_db() -> CardDb {
    let mut db = db();
    db.insert(CardDef {
        id: CardId::new(SIGIL_AMULET),
        name: "sigil amulet".to_string(),
        kind: CardKind::Amulet,
        cost: 1,
        tribes: Tribes::EARTH_SIGIL,
        ..Default::default()
    });
    // 証拠のアミュレットは(card:11003210) と同じ形で、消滅したときに働く能力を持つ。
    // 破壊では働かない [rule:leave.banished-trigger]。
    db.insert(CardDef {
        id: CardId::new(CLUE_AMULET),
        name: "clue amulet".to_string(),
        kind: CardKind::Amulet,
        cost: 1,
        tribes: Tribes::CLUE,
        abilities: vec![Ability::new(
            Watch::on(Event::Banished),
            Effect::Heal(Target::OwnLeader, 2.into()),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(PLAIN),
        name: "plain amulet".to_string(),
        kind: CardKind::Amulet,
        cost: 1,
        ..Default::default()
    });
    db.insert(spell(
        BOARD_DESTROY,
        Effect::Destroy(Target::Chosen(0)),
        Some(ChoiceFilter::BoardCard),
    ));
    db.insert(spell(
        BOARD_BANISH,
        Effect::Banish(Target::Chosen(0)),
        Some(ChoiceFilter::BoardCard),
    ));
    db.insert(spell(
        BANISH_AMULETS,
        Effect::Banish(Target::AllAmulets),
        None,
    ));
    db.insert(spell(
        DESTROY_AMULETS,
        Effect::Destroy(Target::AllAmulets),
        None,
    ));
    db.insert(spell(
        CONSUME_CLUE,
        Effect::ConsumeSigil {
            kind: SigilKind::Clue,
            count: 1,
            then: None,
        },
        None,
    ));
    db.insert(spell(
        CONSUME_TWO_CLUES,
        Effect::ConsumeSigil {
            kind: SigilKind::Clue,
            count: 2,
            then: None,
        },
        None,
    ));
    db.insert(spell(
        CONSUME_TWO_THEN_DESTROY,
        Effect::ConsumeSigil {
            kind: SigilKind::Clue,
            count: 2,
            then: Some(Box::new(Effect::Destroy(Target::EnemyFollowers))),
        },
        None,
    ));
    db.insert(spell(
        STEAL,
        Effect::StealCopy(Target::Chosen(0)),
        Some(ChoiceFilter::EnemyFollower),
    ));
    db.insert(spell(
        RETURN_TO_HAND,
        Effect::ReturnToHand(Target::Chosen(0)),
        Some(ChoiceFilter::AllyCard),
    ));
    db.insert(spell(
        RETURN_RANDOM_SIGIL,
        Effect::ReturnToHand(Target::RandomAllyNamed(CardId::new(SIGIL_AMULET), 1)),
        None,
    ));
    db.insert(CardDef {
        id: CardId::new(BANISHED_FOLLOWER),
        name: "banished follower".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Watch::on(Event::Banished),
            Effect::Heal(Target::OwnLeader, 2.into()),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(GHOST_WITH_TRIGGER),
        name: "banished on leave".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        rewrites: vec![Rewrite::BanishOnLeave],
        abilities: vec![Ability::new(
            Watch::on(Event::Banished),
            Effect::Heal(Target::OwnLeader, 2.into()),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(GRANT_BANISHED),
        name: "grant banished".to_string(),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![
            Ability::new(Trigger::Spell, Effect::GrantText(Target::Chosen(0), 1))
                .choose(ChoiceFilter::AllyCard, 1),
            Ability::at(
                Watch::on(Event::Banished).into(),
                Effect::Heal(Target::OwnLeader, 3.into()),
                AbilityHome::Granted,
            ),
        ],
        ..Default::default()
    });
    db
}

pub(crate) fn amulet(id: u32, card: u32, sigils: u8) -> cardsim_core::Unit {
    let tribes = match card {
        SIGIL_AMULET => Tribes::EARTH_SIGIL,
        CLUE_AMULET => Tribes::CLUE,
        _ => Tribes::NONE,
    };
    let mut u = make_unit_with_tribes(id, card, CardKind::Amulet, 0, 0, Keywords::NONE, 0, tribes);
    u.sigils = sigils;
    u
}

pub(crate) fn follower(id: u32, card: u32) -> cardsim_core::Unit {
    make_unit(id, card, CardKind::Follower, 1, 1, Keywords::NONE, 0)
}
