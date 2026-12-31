//! 山札の出し入れの規則。

use super::fin;
use super::readers::take_cost_list;
use crate::parse::Ctx;
use crate::parse::body::Body;
use crate::parse::cursor::Cur;
use crate::parse::parts::{
    BANISH, CARD, DECK_BOTTOM, DECK_OF, DECK_WO, DUPLICATE, ONE_EACH, OWN, REAPER_CARD, TO,
    TRANSFORMS_TO, WIN_CARD, WO, take_parts,
};
use crate::parse::pronoun::take_target;
use cardsim_core::effect::Target;
use cardsim_core::{CardFilter, Effect};

pub(super) fn rule_dedupe_deck(cur: &mut Cur<'_>, _body: &mut Body, _ctx: &Ctx) -> Option<Effect> {
    take_parts(cur, &[OWN, DECK_OF, DUPLICATE, CARD, WO, ONE_EACH, BANISH]).then_some(())?;
    fin(cur).then_some(Effect::DedupeDeck)
}

/// 「自分のデッキのコスト1、3、5のカードすべてを消滅。」 → `Effect::BanishDeck`。
pub(super) fn rule_banish_deck_costs(
    cur: &mut Cur<'_>,
    _body: &mut Body,
    _ctx: &Ctx,
) -> Option<Effect> {
    cur.eat("自分のデッキのコスト").then_some(())?;
    let bits = take_cost_list(cur)?;
    cur.eat("のカードすべてを消滅").then_some(())?;
    fin(cur).then_some(Effect::BanishDeck(CardFilter {
        cost_in: Some(bits),
        ..CardFilter::ANY
    }))
}

/// デッキから消滅させるカードの元のコストの上限を `CardFilter::max_original_cost` に書き込む（(card:11044110)）。
pub(super) fn rule_banish_deck_original_cost(
    cur: &mut Cur<'_>,
    _body: &mut Body,
    _ctx: &Ctx,
) -> Option<Effect> {
    cur.eat("自分のデッキの元のコスト").then_some(())?;
    let n = cur.take_u8()?;
    cur.eat("以下のカードすべてを消滅").then_some(())?;
    fin(cur).then_some(Effect::BanishDeck(CardFilter {
        max_original_cost: Some(n),
        ..CardFilter::ANY
    }))
}

pub(super) fn rule_win_on_deck_out(
    cur: &mut Cur<'_>,
    _body: &mut Body,
    _ctx: &Ctx,
) -> Option<Effect> {
    take_parts(
        cur,
        &[
            OWN,
            DECK_OF,
            DECK_BOTTOM,
            REAPER_CARD,
            WO,
            WIN_CARD,
            TO,
            TRANSFORMS_TO,
        ],
    )
    .then_some(())?;
    fin(cur).then_some(Effect::TransformDeckBottomToVictory)
}

/// 「自分のデッキを【…デッキ】にする。」 → `Effect::ReplaceDeck`。文面はデッキの名前だけを書くので、中身は名前からスクリプトの定義を引く。
/// 知らない名前は読まない。
pub(super) fn rule_replace_deck(cur: &mut Cur<'_>, _body: &mut Body, _ctx: &Ctx) -> Option<Effect> {
    take_parts(cur, &[OWN, DECK_WO]).then_some(())?;
    let deck = match cur.take_tag()? {
        "アポカリプスデッキ" => cardsim_cards::apocalypse_deck(),
        "マゼルベインデッキ" => cardsim_cards::mazelbane_deck(),
        _ => return None,
    };
    cur.eat("にする").then_some(())?;
    fin(cur).then_some(Effect::ReplaceDeck(deck))
}

pub(super) fn rule_hand_to_deck(cur: &mut Cur<'_>, body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    if cur.eat("自分の手札からランダム") {
        let n = cur.take_u8()?;
        cur.eat("枚をデッキに戻す").then_some(())?;
        return fin(cur).then_some(Effect::RandomHandToDeck(n));
    }
    let target = take_target(cur, body, ctx)?;
    cur.eat("をデッキに戻す").then_some(())?;
    fin(cur).then_some(())?;
    match target {
        Target::Chosen(slot) => Some(Effect::HandToDeck(slot)),
        Target::AllyHandCards => Some(Effect::HandAllToDeck),
        _ => None,
    }
}

pub(super) fn rule_add_to_deck(cur: &mut Cur<'_>, _body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    let mut steps = Vec::new();
    loop {
        let id = ctx.names.take_card(cur)?;
        let n = cur.take_u8().unwrap_or(1);
        let _ = cur.eat("枚");
        steps.push(Effect::AddToDeck(id, n));
        if !cur.eat("と") {
            break;
        }
    }
    cur.eat("を自分のデッキに加える").then_some(())?;
    fin(cur).then_some(())?;
    Some(if steps.len() == 1 {
        steps.pop().expect("one")
    } else {
        Effect::Seq(steps)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parts::*;
    use crate::parse::test_support::*;
    use crate::parse::*;
    use std::collections::HashMap;
    #[test]
    fn a_deck_keeps_one_of_each_card() {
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
                &[
                    OWN,
                    DECK_OF,
                    DUPLICATE,
                    CARD,
                    WO,
                    "それぞれ",
                    ONE_CARD,
                    "になるように消滅。",
                ]
                .concat(),
                &names,
                spell,
            ),
            Effect::DedupeDeck
        );
        unread(
            &[
                ENEMY,
                DECK_OF,
                DUPLICATE,
                CARD,
                WO,
                "それぞれ",
                ONE_CARD,
                "になるように消滅。",
            ]
            .concat(),
            &names,
            spell,
        );
    }

    #[test]
    fn the_cards_of_listed_costs_are_banished() {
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
                "自分のデッキのコスト1、3、5のカードすべてを消滅。",
                &names,
                spell
            ),
            Effect::BanishDeck(CardFilter {
                cost_in: Some(0b10_1010),
                ..CardFilter::ANY
            })
        );
        unread(
            "自分のデッキのコスト1、のカードすべてを消滅。",
            &names,
            spell,
        );
        unread(
            "自分のデッキのコスト99のカードすべてを消滅。",
            &names,
            spell,
        );
    }

    #[test]
    fn the_last_card_of_the_deck_wins_the_game() {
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
                &[
                    OWN,
                    DECK_OF,
                    DECK_BOTTOM,
                    REAPER_CARD,
                    WO,
                    WIN_CARD,
                    TO,
                    TRANSFORMS_TO,
                    "。"
                ]
                .concat(),
                &names,
                spell,
            ),
            Effect::TransformDeckBottomToVictory
        );
        unread(
            &[
                OWN,
                DECK_OF,
                DECK_BOTTOM,
                REAPER_CARD,
                WO,
                WIN_CARD,
                TO,
                TRANSFORMS,
                "。",
            ]
            .concat(),
            &names,
            spell,
        );
    }

    #[test]
    fn the_deck_is_replaced_by_a_named_deck() {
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
                &[OWN, DECK_WO, "【アポカリプスデッキ】", "にする。"].concat(),
                &names,
                spell
            ),
            Effect::ReplaceDeck(cardsim_cards::apocalypse_deck())
        );
        assert_ne!(
            sentence(
                &[OWN, DECK_WO, "【マゼルベインデッキ】", "にする。"].concat(),
                &names,
                spell
            ),
            Effect::ReplaceDeck(cardsim_cards::apocalypse_deck())
        );
        unread("自分のデッキを【試験デッキ】にする。", &names, spell);
        unread("自分のデッキを【守護】にする。", &names, spell);
    }
}
