//! 手札の出し入れと、手札に働く規則。

use super::fin;
use crate::parse::body::{Body, LastRef, parse_body};
use crate::parse::cursor::Cur;
use crate::parse::parts::{
    ADDS, ALL, AMULET, DISCARDS, GA, HAND, INTO_HAND, ONE_CARD, OWN, RANDOM, SAME_NAME, WO,
    take_parts,
};
use crate::parse::pronoun::take_target;
use crate::parse::{CardFilter, CardKind, Ctx, Effect, Target, Value};

pub(super) fn rule_discard_hand_except(
    cur: &mut Cur<'_>,
    _body: &mut Body,
    ctx: &Ctx,
) -> Option<Effect> {
    cur.eat("自分の手札の").then_some(())?;
    let id = ctx.names.take_card(cur)?;
    cur.eat("でないカードすべてを捨てる").then_some(())?;
    fin(cur).then_some(Effect::DiscardHandExcept(id))
}

/// それを消滅させ、同名のカード1枚を手札に加える文：1文の2段。
/// 移した後の選択を読めるよう、同名のカードは選択の枠から引く（(card:10443310)）。
pub(super) fn rule_remove_then_add_same_name(
    cur: &mut Cur<'_>,
    body: &mut Body,
    _ctx: &Ctx,
) -> Option<Effect> {
    cur.eat("それを").then_some(())?;
    let remove: fn(Target) -> Effect = if cur.eat("消滅して、") {
        Effect::Banish
    } else if cur.eat("破壊して、") {
        Effect::Destroy
    } else {
        return None;
    };
    take_parts(cur, &[SAME_NAME, ONE_CARD, WO, OWN, INTO_HAND, ADDS]).then_some(())?;
    fin(cur).then_some(())?;
    let LastRef::Chosen(slot) = body.last else {
        return None;
    };
    body.set_last(LastRef::Added);
    Some(Effect::Seq(vec![
        remove(Target::Chosen(slot)),
        Effect::AddChosenCardToHand(slot),
    ]))
}

/// 「自分の手札すべての奥義ゲージを+nする。」 → `Effect::AddGaugeToHand`。
pub(super) fn rule_hand_gauge(cur: &mut Cur<'_>, _body: &mut Body, _ctx: &Ctx) -> Option<Effect> {
    cur.eat("自分の手札すべての奥義ゲージを+").then_some(())?;
    let n = cur.take_u8()?;
    cur.eat("する").then_some(())?;
    fin(cur).then_some(Effect::AddGaugeToHand(n))
}

pub(super) fn rule_add_to_hand(cur: &mut Cur<'_>, body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    let mut steps = Vec::new();
    loop {
        let id = ctx.names.take_card(cur)?;
        let n = cur.take_u8().unwrap_or(1);
        let _ = cur.eat("枚");
        steps.push(Effect::AddToHand(id, Value::Const(i32::from(n))));
        if !cur.eat("と") {
            break;
        }
    }
    cur.eat("を自分の手札に加える").then_some(())?;
    fin(cur).then_some(())?;
    body.set_last(LastRef::Added);
    Some(if steps.len() == 1 {
        steps.pop().expect("one")
    } else {
        Effect::Seq(steps)
    })
}

/// 自分の手札にそのタイプのアミュレットがあるなら、その中からランダムに1枚を捨てる文。
/// 手札のそのタイプのアミュレットから1枚捨て、後ろの文を `then` にする（(card:11042310)・(card:11043110)）。
pub(super) fn rule_discard_random_amulet_then(
    cur: &mut Cur<'_>,
    body: &mut Body,
    ctx: &Ctx,
) -> Option<Effect> {
    let mut probe = *cur;
    probe.eat("自分の手札に").then_some(())?;
    let tribe = ctx.names.take_tribe(&mut probe)?;
    take_parts(
        &mut probe,
        &[
            AMULET,
            GA,
            "あるなら、",
            "その中の",
            RANDOM,
            ONE_CARD,
            WO,
            DISCARDS,
        ],
    )
    .then_some(())?;
    probe.eat("。").then_some(())?;
    let mut then = body.child();
    parse_body(&mut probe, ctx, &mut then).ok()?;
    if !then.choices.is_empty() {
        return None;
    }
    *cur = probe;
    Some(Effect::DiscardRandomHandMatching {
        filter: CardFilter {
            kind: Some(CardKind::Amulet),
            tribe,
            ..CardFilter::ANY
        },
        then: Box::new(then.assemble()),
    })
}

pub(super) fn rule_discard_hand_matching(
    cur: &mut Cur<'_>,
    _body: &mut Body,
    ctx: &Ctx,
) -> Option<Effect> {
    let mut probe = *cur;
    probe.eat("自分の手札の").then_some(())?;
    let tribe = ctx.names.take_tribe(&mut probe)?;
    probe.eat("アミュレットすべてを捨てる").then_some(())?;
    fin(&mut probe).then_some(())?;
    *cur = probe;
    Some(Effect::DiscardHandMatching(CardFilter {
        kind: Some(CardKind::Amulet),
        tribe,
        ..CardFilter::ANY
    }))
}

pub(super) fn rule_discard(cur: &mut Cur<'_>, body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    if take_parts(cur, &[OWN, HAND, ALL, WO, DISCARDS]) {
        return fin(cur).then_some(Effect::DiscardHand);
    }
    let target = take_target(cur, body, ctx)?;
    cur.eat("を捨てる").then_some(())?;
    fin(cur).then_some(())?;
    match target {
        Target::Chosen(slot) => Some(Effect::Discard(slot)),
        _ => None,
    }
}

pub(super) fn rule_return_to_hand(cur: &mut Cur<'_>, body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    let target = take_target(cur, body, ctx)?;
    cur.eat("を手札に戻す").then_some(())?;
    fin(cur).then_some(Effect::ReturnToHand(target))
}

pub(super) fn rule_put_from_hand(cur: &mut Cur<'_>, body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    let target = take_target(cur, body, ctx)?;
    cur.eat("を自分の場に出す").then_some(())?;
    fin(cur).then_some(())?;
    match target {
        Target::Chosen(slot) => Some(Effect::PutFromHand(slot)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parts::*;
    use crate::parse::test_support::*;
    use crate::parse::*;
    use std::collections::HashMap;
    #[test]
    fn the_hand_is_discarded_except_one_card() {
        let names = Names {
            cards: HashMap::from([
                ("試験用のα".to_string(), CardId::new(5550021)),
                ("試験用のβ".to_string(), CardId::new(5550023)),
            ]),
            classes: vec![("ロイヤル".to_string(), Class::Sword)],
            ..Default::default()
        };
        let spell = CardKind::Spell;
        assert_eq!(
            sentence(
                "自分の手札の『試験用のα』でないカードすべてを捨てる。",
                &names,
                spell
            ),
            Effect::DiscardHandExcept(CardId::new(5550021))
        );
        unread("自分の手札の『試験用のα』すべてを捨てる。", &names, spell);
    }

    #[test]
    fn a_chosen_card_is_removed_and_added_by_its_name() {
        let names = Names {
            cards: HashMap::from([
                ("試験用のα".to_string(), CardId::new(5550021)),
                ("試験用のβ".to_string(), CardId::new(5550023)),
            ]),
            classes: vec![("ロイヤル".to_string(), Class::Sword)],
            ..Default::default()
        };
        let spell = CardKind::Spell;
        // 選択を伴う2段。「同名の」は選択の枠から引く。
        let text = [
            ENEMY,
            FIELD_OF,
            CARD,
            ONE_CARD,
            WO,
            "選ぶ。",
            "それを消滅して、",
            SAME_NAME,
            ONE_CARD,
            WO,
            OWN,
            INTO_HAND,
            ADDS,
            "。",
        ]
        .concat();
        let card = card_abilities(&text, &names, spell);
        assert_eq!(
            card[0].effect,
            Effect::Seq(vec![
                Effect::Banish(Target::Chosen(0)),
                Effect::AddChosenCardToHand(0),
            ])
        );
        unread(
            &[
                "それを消滅して、",
                SAME_NAME,
                ONE_CARD,
                WO,
                OWN,
                INTO_HAND,
                ADDS,
                "。",
            ]
            .concat(),
            &names,
            spell,
        );
    }
}
