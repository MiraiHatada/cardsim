//! 場に出す規則。

use super::fin;
use super::readers::np_card_filter;
use crate::parse::body::{Body, LastRef};
use crate::parse::cursor::Cur;
use crate::parse::noun::{NKind, Zone, take_kind, take_np};
use crate::parse::parts::SAME_NAME_TO_FIELD;
use crate::parse::pronoun::take_target;
use crate::parse::{CardFilter, CardKind, Ctx, Effect, Target, Value};

pub(super) fn rule_direct_summon(
    cur: &mut Cur<'_>,
    _body: &mut Body,
    _ctx: &Ctx,
) -> Option<Effect> {
    cur.eat("これを【直接召喚】する").then_some(())?;
    fin(cur).then_some(Effect::DirectSummon)
}

/// 「『X』『Y』からランダム1枚を自分の場に出す。」 → `Effect::SummonOneOf` （(card:10564122)）。
pub(super) fn rule_summon_one_of(cur: &mut Cur<'_>, body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    let first = ctx.names.take_card(cur)?;
    let second = ctx.names.take_card(cur)?;
    cur.eat("からランダム1枚を").then_some(())?;
    let enemy = if cur.eat("相手の場に出す") {
        true
    } else {
        cur.eat("自分の場に出す").then_some(())?;
        false
    };
    fin(cur).then_some(())?;
    body.set_last(LastRef::Summoned);
    Some(Effect::SummonOneOf {
        cards: [first, second],
        enemy,
    })
}

pub(super) fn rule_summon(cur: &mut Cur<'_>, body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    let mut steps = Vec::new();
    let mut enemy = false;
    loop {
        let id = ctx.names.take_card(cur)?;
        let n = cur.take_u8().unwrap_or(1);
        let _ = cur.eat("枚");
        if !cur.eat("と") {
            if cur.eat("を相手の場に出す") {
                enemy = true;
            } else {
                cur.eat("を自分の場に出す").then_some(())?;
            }
            steps.push(if enemy {
                Effect::SummonForOpponent(id, Value::Const(i32::from(n)))
            } else {
                Effect::Summon(id, Value::Const(i32::from(n)))
            });
            break;
        }
        steps.push(Effect::Summon(id, Value::Const(i32::from(n))));
    }
    fin(cur).then_some(())?;
    body.set_last(LastRef::Summoned);
    Some(if steps.len() == 1 {
        steps.pop().expect("one")
    } else {
        Effect::Seq(steps)
    })
}

/// 「自分のデッキのコストn以下の（クラス）・フォロワーからランダムm枚／m種類を自分の場に出す。」 → `Effect::SummonFromDeck`。
/// 「m枚」はm枚、「m種類」は互いに違うm種類のカード。
/// フィルターはスクリプトが書く `CardFilter`。
pub(super) fn rule_summon_from_deck(
    cur: &mut Cur<'_>,
    body: &mut Body,
    ctx: &Ctx,
) -> Option<Effect> {
    let np = take_np(cur, ctx)?;
    if np.zone != Zone::Deck || np.random.is_none() {
        return None;
    }
    cur.eat("を自分の場に出す").then_some(())?;
    fin(cur).then_some(())?;
    let filter = np_card_filter(&np, false)?;
    body.set_last(LastRef::Summoned);
    Some(Effect::SummonFromDeck {
        filter,
        count: np.random?,
        distinct: np.distinct,
    })
}

/// その中から条件に合うフォロワーすべてを自分の場に出す文 → `Effect::PutOnBoard(Added, filter)` （(card:11014120)）。
/// 「その中」は同じ文で引いたカード。
pub(super) fn rule_put_drawn_on_board(
    cur: &mut Cur<'_>,
    body: &mut Body,
    ctx: &Ctx,
) -> Option<Effect> {
    cur.eat("その中の").then_some(())?;
    let mut filter = CardFilter::default();
    if let Some(class) = ctx.names.take_class(cur)
        && cur.eat("・")
    {
        filter.class = Some(class);
    }
    filter.kind = match take_kind(cur, ctx)? {
        NKind::Follower => Some(CardKind::Follower),
        NKind::Amulet => Some(CardKind::Amulet),
        NKind::Spell => Some(CardKind::Spell),
        NKind::Any => None,
        NKind::Crest => return None,
    };
    cur.eat("すべてを自分の場に出す").then_some(())?;
    fin(cur).then_some(())?;
    body.set_last(LastRef::Added);
    Some(Effect::PutOnBoard(Target::Added, filter))
}

/// 付与された【ラストワード】の中で、これと同じ名前のカード1枚を自分の場に出す文 → `Effect::SummonDeadCard` （(card:10953310)）。
pub(super) fn rule_summon_dead_card(
    cur: &mut Cur<'_>,
    body: &mut Body,
    ctx: &Ctx,
) -> Option<Effect> {
    if take_target(cur, body, ctx)? != Target::This {
        return None;
    }
    cur.eat(SAME_NAME_TO_FIELD).then_some(())?;
    fin(cur).then_some(Effect::SummonDeadCard)
}

#[cfg(test)]
mod tests {
    use crate::parse::test_support::*;
    use crate::parse::*;
    use std::collections::HashMap;
    #[test]
    fn the_card_is_directly_summoned() {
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
            sentence("これを【直接召喚】する。", &names, spell),
            Effect::DirectSummon
        );
        unread("これを【直接召喚】しない。", &names, spell);
    }

    #[test]
    fn one_of_two_named_cards_is_summoned() {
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
                "『試験用のα』『試験用のβ』からランダム1枚を相手の場に出す。",
                &names,
                spell
            ),
            Effect::SummonOneOf {
                cards: [CardId::new(5550021), CardId::new(5550023)],
                enemy: true,
            }
        );
        unread(
            "『試験用のα』からランダム1枚を相手の場に出す。",
            &names,
            spell,
        );
    }
}
