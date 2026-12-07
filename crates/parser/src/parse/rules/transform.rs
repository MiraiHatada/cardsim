//! 変身の規則。

use super::fin;
use super::readers::is_random_pick;
use crate::parse::body::{Body, LastRef};
use crate::parse::cursor::Cur;
use crate::parse::parts::{
    ALL, CARD, COPY, COST_SUM, DECK_OF, ENEMY, FIELD_OF, FOLLOWER, FROM, FROM_DECK, FUSED, NO,
    ONE_CARD, OWN, RANDOM, THAT, TO, TRANSFORMS, take_parts,
};
use crate::parse::pronoun::take_target;
use crate::parse::{CardId, Cond, Ctx, Effect, Target};

/// 選んだカードを、相手のデッキのランダムな1枚のコピーに変える文（(card:10602210)）。
pub(super) fn rule_transform_to_enemy_deck_copy(
    cur: &mut Cur<'_>,
    body: &mut Body,
    _ctx: &Ctx,
) -> Option<Effect> {
    take_parts(
        cur,
        &[
            THAT, ENEMY, FROM_DECK, RANDOM, ONE_CARD, NO, COPY, TO, TRANSFORMS,
        ],
    )
    .then_some(())?;
    fin(cur).then_some(())?;
    let LastRef::Chosen(slot) = body.last else {
        return None;
    };
    Some(Effect::TransformChosenToEnemyDeckCopy(slot))
}

/// 「自分の手札と自分のデッキの『X』すべては『Y』に変身する。」：1文で1段（(card:10741310)）。
pub(super) fn rule_transform_hand_and_deck(
    cur: &mut Cur<'_>,
    _body: &mut Body,
    ctx: &Ctx,
) -> Option<Effect> {
    cur.eat("自分の手札と自分のデッキの").then_some(())?;
    let from = ctx.names.take_card(cur)?;
    cur.eat("すべては").then_some(())?;
    let into = ctx.names.take_card(cur)?;
    cur.eat("に変身する").then_some(())?;
    fin(cur).then_some(Effect::TransformHandAndDeck { from, into })
}

pub(super) fn rule_transform(cur: &mut Cur<'_>, body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    let target = take_target(cur, body, ctx)?;
    if !cur.eat("は") && !cur.eat("が") {
        return None;
    }
    let id = ctx.names.take_card(cur)?;
    cur.eat("に変身する").then_some(())?;
    fin(cur).then_some(())?;
    // 手札のスペルからランダムな1枚を変身させ、そのコストを0にする文。
    // 後の文が同じカードを指すので、変身の前に覚える（覚えないと、後の段がもう一度ランダムに選ぶ。(card:10334120)）。
    let next_sentence = cur.rest().split('。').next().unwrap_or_default();
    if is_random_pick(&target) && next_sentence.contains("それ") {
        body.set_last(LastRef::Remembered);
        return Some(Effect::Seq(vec![
            Effect::Remember(target),
            Effect::Transform(Target::Remembered, id),
        ]));
    }
    // 後ろの文の「それ」が前の選択を指さないよう、ランダムに選んだカードの後は参照を切る。
    if is_random_pick(&target) {
        body.set_last(LastRef::None);
    }
    Some(Effect::Transform(target, id))
}

/// 自分の場のフォロワーすべてを、デッキのフォロワーのランダムな1枚のコピーに変える文 → `Effect::TransformAllToDeckFollower` （(card:10533310)）。
/// フォロワーごとにデッキから1枚ずつ選ぶ1段の効果。
pub(super) fn rule_transform_all_to_deck_follower(
    cur: &mut Cur<'_>,
    _body: &mut Body,
    _ctx: &Ctx,
) -> Option<Effect> {
    take_parts(cur, &[OWN, FIELD_OF, FOLLOWER, ALL, "はそれぞれ、"]).then_some(())?;
    take_parts(
        cur,
        &[
            OWN, DECK_OF, FOLLOWER, FROM, RANDOM, ONE_CARD, NO, COPY, TO, TRANSFORMS,
        ],
    )
    .then_some(())?;
    fin(cur).then_some(Effect::TransformAllToDeckFollower)
}

/// 【融合】したカードのコストの合計で変身する文と、その下の表（「　1　⇒『X』」「3以上⇒『Y』」）→ 【融合】したコストの段による `IfElse` の入れ子。
/// 表は行を順に実行する文ではないので、条件を大きい方から入れ子にして1度だけ判定する（(card:90072110)・(card:90072120)）。
pub(super) fn rule_fused_cost_transform(
    cur: &mut Cur<'_>,
    _body: &mut Body,
    ctx: &Ctx,
) -> Option<Effect> {
    let mut probe = *cur;
    take_parts(
        &mut probe,
        &[
            "これに",
            FUSED,
            CARD,
            NO,
            "コストの",
            COST_SUM,
            TRANSFORMS,
            "。",
        ],
    )
    .then_some(())?;
    let mut exact: Vec<(u8, CardId)> = Vec::new();
    // 最後の「n以上」が最も高い段で、そこで表が終わる。
    let (n, id) = loop {
        probe.skip_ws();
        let n = probe.take_u8()?;
        let above = probe.eat("以上");
        probe.skip_ws();
        probe.eat("⇒").then_some(())?;
        let id = ctx.names.take_card(&mut probe)?;
        if above {
            break (n, id);
        }
        exact.push((n, id));
    };
    probe.skip_ws();
    if !probe.done() {
        // 表の後ろに文が続くなら、この形ではない。
        return None;
    }
    // 段は「1」から1ずつ増えて並び、最後だけが「n以上」で、nは直前の段＋1。
    // 段の欠け・重複・逆順の表は読まない（表に無い段の条件を補わない）。
    if !exact
        .iter()
        .enumerate()
        .all(|(index, (step, _))| usize::from(*step) == index + 1)
    {
        return None;
    }
    let last = exact.last().map(|(step, _)| *step)?;
    if last.checked_add(1) != Some(n) {
        return None;
    }
    let mut effect = exact
        .iter()
        .map(|(_, id)| Effect::TransformInHand(*id))
        .next()?;
    for (n, id) in exact.iter().skip(1) {
        effect = Effect::IfElse(
            Cond::FusedCostAtLeast(*n),
            Box::new(Effect::TransformInHand(*id)),
            Box::new(effect),
        );
    }
    *cur = probe;
    Some(Effect::IfElse(
        Cond::FusedCostAtLeast(n),
        Box::new(Effect::TransformInHand(id)),
        Box::new(effect),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parts::*;
    use crate::parse::test_support::*;
    use crate::parse::*;
    use std::collections::HashMap;

    #[test]
    fn a_fusion_table_transforms_by_the_fused_cost() {
        let names = Names {
            cards: HashMap::from([
                ("試験用のα".to_string(), CardId::new(5550011)),
                ("試験用のβ".to_string(), CardId::new(5550012)),
                ("試験用のγ".to_string(), CardId::new(5550013)),
            ]),
            tribes: vec![("アーティファクト".to_string(), Tribes::ARTIFACT)],
            ..Default::default()
        };
        let fused = [
            "これに",
            FUSED,
            CARD,
            NO,
            "コストの",
            COST_SUM,
            TRANSFORMS,
            "。",
        ]
        .concat();
        let text = format!(
            "【融合】アーティファクト・カード\n{fused}\n　1　⇒『試験用のα』\n　2　⇒『試験用のβ』\n3以上⇒『試験用のγ』"
        );
        let card = card_abilities(&text, &names, CardKind::Follower);
        assert_eq!(card.len(), 1, "{card:?}");
        assert_eq!(card[0].trigger, Trigger::Fused);
        assert_eq!(
            card[0].choices[0].filter,
            ChoiceFilter::FusionMaterial(FusionFilter::Kind {
                kind: None,
                class: None,
                tribe: Tribes::ARTIFACT,
            })
        );
        // 表の高い段から `IfElse` を入れ子にし、条件を1度だけ判定する。
        assert_eq!(
            card[0].effect,
            Effect::IfElse(
                Cond::FusedCostAtLeast(3),
                Box::new(Effect::TransformInHand(CardId::new(5550013))),
                Box::new(Effect::IfElse(
                    Cond::FusedCostAtLeast(2),
                    Box::new(Effect::TransformInHand(CardId::new(5550012))),
                    Box::new(Effect::TransformInHand(CardId::new(5550011))),
                )),
            )
        );
        // 似ているが「n以上」の段の無い表は読まない。
        unread(
            &format!("{fused}\n　1　⇒『試験用のα』\n　2　⇒『試験用のβ』"),
            &names,
            CardKind::Follower,
        );
        // 似ているが、段の欠けた表・最後の段が直前の段＋1でない表・段の逆順の表は読まない。
        unread(
            &format!("{fused}\n　1　⇒『試験用のα』\n　3　⇒『試験用のβ』\n4以上⇒『試験用のγ』"),
            &names,
            CardKind::Follower,
        );
        unread(
            &format!("{fused}\n　1　⇒『試験用のα』\n　2　⇒『試験用のβ』\n2以上⇒『試験用のγ』"),
            &names,
            CardKind::Follower,
        );
        unread(
            &format!("{fused}\n　2　⇒『試験用のα』\n　1　⇒『試験用のβ』\n3以上⇒『試験用のγ』"),
            &names,
            CardKind::Follower,
        );
    }

    #[test]
    fn a_fusion_table_does_not_overflow_the_last_step() {
        let names = Names {
            cards: HashMap::from([("試験用のα".to_string(), CardId::new(5550021))]),
            ..Default::default()
        };
        let mut text = [
            "これに",
            FUSED,
            CARD,
            NO,
            "コストの",
            COST_SUM,
            TRANSFORMS,
            "。",
        ]
        .concat();
        for n in 1..=255 {
            text.push_str(&format!("\n{n}⇒『試験用のα』"));
        }
        text.push_str("\n0以上⇒『試験用のα』");
        unread(&text, &names, CardKind::Follower);
    }

    #[test]
    fn the_hand_and_the_deck_are_transformed() {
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
                "自分の手札と自分のデッキの『試験用のα』すべては『試験用のβ』に変身する。",
                &names,
                spell,
            ),
            Effect::TransformHandAndDeck {
                from: CardId::new(5550021),
                into: CardId::new(5550023),
            }
        );
        unread(
            "自分の手札と相手のデッキの『試験用のα』すべては『試験用のβ』に変身する。",
            &names,
            spell,
        );
    }

    #[test]
    fn the_chosen_card_becomes_an_enemy_deck_copy() {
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
            card_abilities(
                &[
                    OWN,
                    HAND,
                    ONE_CARD,
                    WO,
                    "選ぶ。",
                    THAT,
                    ENEMY,
                    FROM_DECK,
                    RANDOM,
                    ONE_CARD,
                    NO,
                    COPY,
                    TO,
                    TRANSFORMS,
                    "。",
                ]
                .concat(),
                &names,
                spell,
            )[0]
            .effect,
            Effect::TransformChosenToEnemyDeckCopy(0)
        );
        // 選ぶ枚数が1枚でない文は読まない。
        unread(
            &[
                OWN,
                HAND,
                ONE_CARD,
                WO,
                "選ぶ。",
                THAT,
                ENEMY,
                FROM_DECK,
                RANDOM,
                "2枚",
                NO,
                COPY,
                TO,
                TRANSFORMS,
                "。",
            ]
            .concat(),
            &names,
            spell,
        );
        // 選ぶ文の無い「それ」は読まない。
        unread(
            &[
                THAT, ENEMY, FROM_DECK, RANDOM, ONE_CARD, NO, COPY, TO, TRANSFORMS, "。",
            ]
            .concat(),
            &names,
            spell,
        );
    }

    #[test]
    fn all_followers_become_a_copy_of_a_deck_follower() {
        let names = Names::default();
        // 自分の場のフォロワーを、デッキのフォロワーのコピーに変身させる。
        let transform = [
            OWN,
            FIELD_OF,
            FOLLOWER,
            ALL,
            "はそれぞれ、",
            OWN,
            DECK_OF,
            FOLLOWER,
            FROM,
            RANDOM,
            ONE_CARD,
            NO,
            COPY,
            TO,
            TRANSFORMS,
            "。",
        ]
        .concat();
        assert_eq!(
            sentence(&transform, &names, CardKind::Spell),
            Effect::TransformAllToDeckFollower
        );
        // コピーする枚数が1枚でない変身は読まない。
        unread(
            &[
                OWN,
                FIELD_OF,
                FOLLOWER,
                ALL,
                "はそれぞれ、",
                OWN,
                DECK_OF,
                FOLLOWER,
                FROM,
                RANDOM,
                "2枚",
                NO,
                COPY,
                TO,
                TRANSFORMS,
                "。",
            ]
            .concat(),
            &names,
            CardKind::Spell,
        );
    }

    #[test]
    fn a_random_transform_that_the_next_sentence_refers_to_is_remembered() {
        // 「自分の手札のスペルからランダム1枚は『X』に変身する。…それのコストを…」：後の文が同じカードを指すので、変身の前に覚える。
        let names = Names {
            cards: HashMap::from([("試験用の偽証".to_string(), CardId::new(5550005))]),
            ..Default::default()
        };
        let text = [
            OWN,
            HAND_OF,
            "スペル",
            FROM,
            RANDOM,
            ONE_CARD,
            "は",
            "『試験用の偽証』",
            TO,
            TRANSFORMS,
            "。",
            "ターン終了まで、",
            "それのコストを",
            "1",
            "にする。",
        ]
        .concat();
        let mut card = card_abilities(&text, &names, CardKind::Spell);
        crate::morph::best_shape_abilities(&mut card);
        assert_eq!(
            card[0].effect,
            Effect::Seq(vec![
                Effect::Remember(Target::RandomAllyHandCardsMatching(
                    CardFilter {
                        kind: Some(CardKind::Spell),
                        ..CardFilter::ANY
                    },
                    1,
                )),
                Effect::Transform(Target::Remembered, CardId::new(5550005)),
                Effect::SetCostUntilEndOfTurn(Target::Remembered, 1),
            ])
        );
        // 後の文が「それ」を指さないなら覚えない。
        let card = card_abilities(
            "自分の手札のスペルからランダム1枚は『試験用の偽証』に変身する。",
            &names,
            CardKind::Spell,
        );
        assert_eq!(
            card[0].effect,
            Effect::Transform(
                Target::RandomAllyHandCardsMatching(
                    CardFilter {
                        kind: Some(CardKind::Spell),
                        ..CardFilter::ANY
                    },
                    1,
                ),
                CardId::new(5550005)
            )
        );
        // 変身先の無い文は読まない。
        unread(
            "自分の手札のスペルからランダム1枚は変身する。",
            &names,
            CardKind::Spell,
        );
    }
}
