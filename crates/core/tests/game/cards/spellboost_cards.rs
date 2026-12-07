//! 【スペルブースト】のテストのカード。

pub(crate) use crate::common::*;
use cardsim_core::effect::Target as EffectTarget;
use cardsim_core::{Ability, CardDb, CardDef, CardId, CardKind, ChoiceFilter, Effect, Trigger};

/// スペル。手札のカードすべてのコストを1下げ、+1/+1する（範囲の対象）。
pub(crate) const RANGE: u32 = 400;

/// スペル。自分の手札1枚をデッキに戻し、そのカードのコストを1下げる（id で指す対象）。
pub(crate) const TO_DECK_AND_CHEAPEN: u32 = 401;

pub(crate) fn spellboost_db() -> CardDb {
    let mut db = db();
    let spell = |id: u32, effect: Effect, choices: Vec<(ChoiceFilter, i32)>| CardDef {
        id: CardId::new(id),
        name: format!("spellboost state test {id}"),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![
            choices
                .into_iter()
                .fold(Ability::new(Trigger::Spell, effect), |a, (f, n)| {
                    a.choose(f, n)
                }),
        ],
        ..Default::default()
    };
    db.insert(spell(
        RANGE,
        Effect::Seq(vec![
            Effect::ModifyCost(EffectTarget::AllyHandCards, -1),
            Effect::Buff(EffectTarget::AllyHandCards, 1, 1),
        ]),
        vec![],
    ));
    db.insert(spell(
        TO_DECK_AND_CHEAPEN,
        Effect::Seq(vec![
            Effect::HandToDeck(0),
            Effect::ModifyCost(EffectTarget::Chosen(0), -1),
        ]),
        vec![(ChoiceFilter::AllyHandCard, 1)],
    ));
    db
}
