//! 引く規則。

use super::fin;
use super::readers::take_value;
use crate::parse::body::{Body, LastRef};
use crate::parse::cursor::Cur;
use crate::parse::noun::{NKind, take_kind};
use crate::parse::parts::{DRAWS, FOLLOWER, FROM_DECK, ONE_CARD, OWN, WO, take_parts};
use crate::parse::{CardFilter, CardKind, Ctx, Effect, Value, keyword_of};

/// 「自分のデッキから『X』すべてを引く。」 → `Effect::DrawFiltered`。枚数の上限は `u8::MAX` （(card:10022120)）。
pub(super) fn rule_draw_all_named(cur: &mut Cur<'_>, body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    cur.eat("自分のデッキから").then_some(())?;
    let id = ctx.names.take_card(cur)?;
    cur.eat("すべてを引く").then_some(())?;
    fin(cur).then_some(())?;
    body.set_last(LastRef::Added);
    Some(Effect::DrawFiltered(
        CardFilter {
            card: Some(id),
            ..CardFilter::ANY
        },
        u8::MAX,
    ))
}

/// 能力のXをコストに持つフォロワーを1枚引く文 → そのコストの `CardFilter` （(card:10111140)）。
pub(super) fn rule_draw_cost_x(cur: &mut Cur<'_>, body: &mut Body, _ctx: &Ctx) -> Option<Effect> {
    take_parts(
        cur,
        &[OWN, FROM_DECK, "コストXの", FOLLOWER, ONE_CARD, WO, DRAWS],
    )
    .then_some(())?;
    fin(cur).then_some(())?;
    let cost = body.value_of_x()?;
    body.set_last(LastRef::Added);
    Some(Effect::DrawFiltered(
        CardFilter {
            kind: Some(CardKind::Follower),
            cost: Some(Box::new(cost)),
            ..CardFilter::ANY
        },
        1,
    ))
}

pub(super) fn rule_draw_for_opponent(
    cur: &mut Cur<'_>,
    _body: &mut Body,
    _ctx: &Ctx,
) -> Option<Effect> {
    cur.eat("相手は自身のデッキから").then_some(())?;
    let n = cur.take_u8()?;
    cur.eat("枚を引く").then_some(())?;
    fin(cur).then_some(Effect::DrawForOpponent(n))
}

pub(super) fn rule_draw(cur: &mut Cur<'_>, body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    let mut probe = *cur;
    if !probe.eat("自分のデッキから") {
        return None;
    }
    let mut filter = CardFilter::default();
    let mut filtered = false;
    if let Some(id) = ctx.names.take_card(&mut probe) {
        filter.card = Some(id);
        filtered = true;
    } else {
        loop {
            let mut next = probe;
            if next.eat("コスト")
                && let Some(n) = next.take_u8()
            {
                if next.eat("以上") {
                    filter.min_cost = Some(n);
                    let _ = next.eat("の");
                } else if next.eat("以下") {
                    filter.max_cost = Some(n);
                    let _ = next.eat("の");
                } else if next.eat("の") {
                    filter.min_cost = Some(n);
                    filter.max_cost = Some(n);
                } else {
                    break;
                }
                probe = next;
                filtered = true;
                continue;
            }
            let mut next = probe;
            if let Some(class) = ctx.names.take_class(&mut next)
                && next.eat("・")
            {
                filter.class = Some(class);
                probe = next;
                filtered = true;
                continue;
            }
            // 「体力4のフォロワー」：印刷された体力。
            let mut next = probe;
            if next.eat("体力")
                && let Some(n) = next.take_u8()
                && next.eat("の")
            {
                filter.life = Some(n);
                probe = next;
                filtered = true;
                continue;
            }
            // 「元のコストn以上」：印刷されたコスト（コスト変更を参照しない）[rule:cond.original-cost]。
            let mut next = probe;
            if next.eat("元のコスト")
                && let Some(n) = next.take_u8()
                && next.eat("以上")
            {
                let _ = next.eat("の");
                filter.min_original_cost = Some(n);
                probe = next;
                filtered = true;
                continue;
            }
            // 「【融合】を持つカード」：融合の素材を選ぶ枠を持つ。
            let mut next = probe;
            if next.eat("【融合】を持つ") {
                filter.fusion = true;
                probe = next;
                filtered = true;
                continue;
            }
            if let Some(kind) = take_kind(&mut probe, ctx) {
                filter.kind = match kind {
                    NKind::Follower => Some(CardKind::Follower),
                    NKind::Spell => Some(CardKind::Spell),
                    NKind::Amulet => Some(CardKind::Amulet),
                    _ => None,
                };
                filtered = true;
                continue;
            }
            let mut next = probe;
            if next.peek("【")
                && let Some(token) = next.take_tag()
                && let Some(kw) = keyword_of(token)
                && next.eat("を持つ")
            {
                filter.keywords = filter.keywords | kw;
                probe = next;
                filtered = true;
                continue;
            }
            break;
        }
    }
    // 「X枚を引く」: `Effect::Draw` takes a `Value`, so 「X枚を引く」 is one step
    // (`Draw(X)`) and 「1枚を引くのではなく3枚を引く」 is `Draw(Value::when(…))`
    // （`Draw(X)`）で、「1枚を引くのではなく3枚を引く」は `Draw(Value::when(…))`。
    // フィルター付きのドローも素の数を取る。
    let count = match probe.take_u8() {
        Some(n) => Count::Fixed(n),
        None => Count::X(take_value(&mut probe, body)?),
    };
    // 「2種類を引く」：フィルターのカードを、すべて違うものとしてその枚数引く（`Effect::DrawFilteredDistinct`）。
    if probe.eat("種類") {
        let Count::Fixed(n) = count else {
            return None;
        };
        if !filtered {
            return None;
        }
        probe.eat("を引く").then_some(())?;
        fin(&mut probe).then_some(())?;
        *cur = probe;
        body.set_last(LastRef::Added);
        return Some(Effect::DrawFilteredDistinct(filter, n));
    }
    probe.eat("枚").then_some(())?;
    probe.eat("を引く").then_some(())?;
    fin(&mut probe).then_some(())?;
    *cur = probe;
    body.set_last(LastRef::Added);
    Some(match (count, filtered) {
        (Count::Fixed(n), true) => Effect::DrawFiltered(filter, n),
        (Count::Fixed(n), false) => Effect::Draw(Value::Const(i32::from(n))),
        (Count::X(value), true) => {
            Effect::RepeatX(value, Box::new(Effect::DrawFiltered(filter, 1)))
        }
        (Count::X(value), false) => Effect::Draw(value),
    })
}

/// 素の数の「N枚」か、`Value`（X）。
enum Count {
    Fixed(u8),
    X(Value),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::test_support::*;
    use crate::parse::*;
    use std::collections::HashMap;
    #[test]
    fn the_cards_of_one_name_are_all_drawn() {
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
            sentence("自分のデッキから『試験用のα』すべてを引く。", &names, spell),
            Effect::DrawFiltered(
                CardFilter {
                    card: Some(CardId::new(5550021)),
                    ..CardFilter::ANY
                },
                u8::MAX,
            )
        );
        unread("自分のデッキのカードすべてを引く。", &names, spell);
    }

    #[test]
    fn the_follower_of_cost_x_is_drawn() {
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
            abilities(
                &[
                    OWN,
                    FROM_DECK,
                    "コストXの",
                    FOLLOWER,
                    ONE_CARD,
                    WO,
                    DRAWS,
                    "。",
                    "Xは自分の【コンボ】である。",
                ]
                .concat(),
                &names,
                spell,
            )[0]
            .effect,
            Effect::DrawFiltered(
                CardFilter {
                    kind: Some(CardKind::Follower),
                    cost: Some(Box::new(Value::Combo)),
                    ..CardFilter::ANY
                },
                1,
            )
        );
        unread(
            &[
                OWN,
                FROM_DECK,
                "コストXの",
                FOLLOWER,
                ONE_CARD,
                WO,
                DRAWS,
                "。",
            ]
            .concat(),
            &names,
            spell,
        );
    }

    #[test]
    fn an_x_card_draw_is_one_draw_with_the_x_count() {
        // `Draw` は `Value` を取るので、X枚を引く文はスクリプトの形で `Draw(X)` になる。
        let text = [
            OWN,
            FROM_DECK,
            "X枚",
            WO,
            DRAWS,
            "。",
            "Xは",
            OWN,
            "【コンボ】である。",
        ]
        .concat();
        let x_draw = abilities(&text, &Names::default(), CardKind::Spell);
        assert_eq!(x_draw.len(), 1);
        assert_eq!(x_draw[0].effect, Effect::Draw(Value::Combo));
    }
}
