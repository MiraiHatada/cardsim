//! コストを変える規則。

use cardsim_core::CostChange;

use super::fin;
use super::readers::np_card_filter;
use super::readers::take_signed;
use crate::parse::body::Body;
use crate::parse::cursor::Cur;
use crate::parse::noun::{Zone, take_np};
use crate::parse::parts::{ALL, ENEMY, HALVE, HALVE_DECK_COST_HEAD, NO, OWN, take_parts};
use crate::parse::{Ctx, Effect, Target};

pub(super) fn rule_modify_cost(cur: &mut Cur<'_>, body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    // デッキのフォロワーすべてのコストを変える文：この時点のデッキのカードに働く（(card:10334120)）。
    let mut deck = *cur;
    if let Some(np) = take_np(&mut deck, ctx)
        && np.zone == Zone::Deck
        && np.all
        && deck.eat("のコストを")
        && let Some(filter) = np_card_filter(&np, true)
    {
        let delta = take_signed(&mut deck)? as i8;
        deck.eat("する").then_some(())?;
        fin(&mut deck).then_some(())?;
        *cur = deck;
        return Some(Effect::ModifyDeckCosts {
            filter,
            change: CostChange::Add(delta),
        });
    }
    // 自分の手札のフォロワーすべて、またはタイプを絞った手札のカードすべてのコストを変える文：名詞句が手札のカードを名指す。
    let mut probe = *cur;
    if let Some(np) = take_np(&mut probe, ctx)
        && np.zone == Zone::Hand
        && probe.eat("のコストを")
        && let Some(target) = np.to_target()
    {
        let delta = take_signed(&mut probe)? as i8;
        probe.eat("する").then_some(())?;
        fin(&mut probe).then_some(())?;
        *cur = probe;
        return Some(Effect::ModifyCost(target, delta));
    }
    // 相手のターン終了まで相手の手札すべてのコストを変える形。
    if take_parts(
        cur,
        &[
            ENEMY,
            "ターン終了まで、",
            ENEMY,
            "手札",
            ALL,
            NO,
            "コストを",
        ],
    ) {
        let delta = take_signed(cur)? as i8;
        cur.eat("する").then_some(())?;
        fin(cur).then_some(())?;
        return Some(Effect::ModifyCostUntilOpponentTurnEnd(
            Target::EnemyHandCards,
            delta,
        ));
    }
    // ターン終了まで自分の手札すべてのコストを変える形。
    if take_parts(cur, &["ターン終了まで、", OWN, "手札", ALL, NO, "コストを"]) {
        let delta = take_signed(cur)? as i8;
        cur.eat("する").then_some(())?;
        fin(cur).then_some(())?;
        return Some(Effect::ModifyCostUntilEndOfTurn(
            Target::AllyHandCards,
            delta,
        ));
    }
    let until_turn_end = cur.eat("ターン終了まで、");
    let target = if cur.eat("これのコストを") {
        Target::This
    } else if cur.eat("それのコストを") {
        body.last_target()?
    } else {
        return None;
    };
    // 「Nにする」は `SetCost`、「±Nする」は `ModifyCost`。
    let mut probe = *cur;
    if let Some(n) = probe.take_u8()
        && probe.eat("にする")
    {
        fin(&mut probe).then_some(())?;
        *cur = probe;
        return Some(if until_turn_end {
            Effect::SetCostUntilEndOfTurn(target, n)
        } else {
            Effect::SetCost(target, n)
        });
    }
    let delta = take_signed(cur)? as i8;
    cur.eat("する").then_some(())?;
    fin(cur).then_some(())?;
    Some(if until_turn_end {
        Effect::ModifyCostUntilEndOfTurn(target, delta)
    } else {
        Effect::ModifyCost(target, delta)
    })
}

/// デッキのカードすべてのコストを半分にする文 → `Effect::HalveDeckCosts` （(card:10244120)）。
pub(super) fn rule_halve_deck_costs(
    cur: &mut Cur<'_>,
    _body: &mut Body,
    _ctx: &Ctx,
) -> Option<Effect> {
    take_parts(cur, &[HALVE_DECK_COST_HEAD, HALVE]).then_some(())?;
    fin(cur).then_some(Effect::HalveDeckCosts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parts::*;
    use crate::parse::test_support::*;
    use crate::parse::*;
    #[test]
    fn the_deck_costs_are_halved() {
        let names = Names::default();
        // デッキすべてのコストを半分にする。
        let halve = [HALVE_DECK_COST_HEAD, HALVE, "。"].concat();
        assert_eq!(
            sentence(&halve, &names, CardKind::Spell),
            Effect::HalveDeckCosts
        );
        // 似ているが、デッキのフォロワーに限ったコストの半減は読まない。
        unread(
            &[OWN, DECK_OF, FOLLOWER, ALL, "のコストを", HALVE, "。"].concat(),
            &names,
            CardKind::Spell,
        );
    }

    #[test]
    fn a_deck_cost_change_applies_to_the_deck() {
        // デッキのフォロワーすべてのコストを下げる文：この時点のデッキのカード。
        let names = Names::default();
        let text = [OWN, DECK_OF, FOLLOWER, ALL, "のコストを", "-2する。"].concat();
        let card = sentence(&text, &names, CardKind::Spell);
        assert_eq!(
            card,
            Effect::ModifyDeckCosts {
                filter: CardFilter {
                    kind: Some(CardKind::Follower),
                    ..CardFilter::ANY
                },
                change: CostChange::Add(-2),
            }
        );
        // 似ているが、デッキのフォロワーの攻撃力はこの形では読まない。
        unread(
            "自分のデッキのフォロワーすべての攻撃力を+1する。",
            &names,
            CardKind::Spell,
        );
    }
}
