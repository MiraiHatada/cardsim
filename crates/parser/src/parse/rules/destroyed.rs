//! このバトル中に破壊されたカードを扱う規則。

use super::fin;
use crate::parse::body::{Body, LastRef};
use crate::parse::cursor::Cur;
use crate::parse::parts::{
    ADDS, AND, CARD, DESTROYED, DESTROYED_THIS_BATTLE, FACE_DOWN, FOLLOWER, FROM, HAS,
    HIGHEST_ORIGINAL_COST, INTO_DECK, INTO_FIELD, LAST_WORDS, ONE_CARD, ONE_CARD_EACH, OWN, RANDOM,
    SAME_NAME_ONE, THIS_BATTLE, WO, take_parts,
};
use crate::parse::{Ctx, Effect, Tribes};

/// このバトル中に破壊された、自分の元のコストが最大のフォロワー1枚と同名のカードをデッキに加える文（(card:10901310)）。
pub(super) fn rule_destroyed_highest_cost_to_deck(
    cur: &mut Cur<'_>,
    _body: &mut Body,
    _ctx: &Ctx,
) -> Option<Effect> {
    take_parts(
        cur,
        &[
            THIS_BATTLE,
            DESTROYED,
            OWN,
            HIGHEST_ORIGINAL_COST,
            FOLLOWER,
            FROM,
            RANDOM,
            ONE_CARD,
            AND,
            "同名の",
            CARD,
            ONE_CARD,
            WO,
            FACE_DOWN,
            OWN,
            INTO_DECK,
            ADDS,
        ],
    )
    .then_some(())?;
    fin(cur).then_some(Effect::AddDestroyedHighestCostToDeck)
}

/// このバトルで破壊された自分のフォロワーからランダムにn種類を選び、同名のカードを1枚ずつ場に出す文 → `Effect::SummonDestroyedFollowers`（(card:10903210)）。
pub(super) fn rule_summon_destroyed_followers(
    cur: &mut Cur<'_>,
    body: &mut Body,
    _ctx: &Ctx,
) -> Option<Effect> {
    take_parts(cur, &[THIS_BATTLE, DESTROYED, OWN, FOLLOWER, FROM, RANDOM]).then_some(())?;
    let count = cur.take_u8()?;
    let distinct = cur.eat("種類");
    if !distinct {
        cur.eat("枚").then_some(())?;
    }
    take_parts(
        cur,
        &[
            AND,
            "同名の",
            CARD,
            ONE_CARD_EACH,
            WO,
            OWN,
            INTO_FIELD,
            "出す",
        ],
    )
    .then_some(())?;
    fin(cur).then_some(())?;
    body.set_last(LastRef::Summoned);
    Some(Effect::SummonDestroyedFollowers { count, distinct })
}

/// 「このバトル中に破壊された自分の…」の候補：破壊されたタイプのフォロワー、または印刷されたコスト／【ラストワード】のフィルターを持つ破壊されたアミュレット。
enum DestroyedPool {
    Followers(Tribes),
    Amulets {
        /// 「元のコスト最大の」が最大のコストで選ぶときは `None`。
        max_cost: Option<u8>,
        last_words: bool,
        highest_cost: bool,
    },
}

/// （タイプ・）フォロワー、または元のコストn以下で【ラストワード】持ちのアミュレットなどを「」で括った句（「」の形はそれ自身が1つのフィルター）。
fn take_destroyed_pool(cur: &mut Cur<'_>, ctx: &Ctx) -> Option<DestroyedPool> {
    let mut probe = *cur;
    if let Some(quoted) = probe.take_quoted() {
        let mut inner = Cur::new(quoted);
        let pool = take_destroyed_pool_unquoted(&mut inner, ctx)?;
        if !inner.done() {
            return None;
        }
        *cur = probe;
        return Some(pool);
    }
    take_destroyed_pool_unquoted(cur, ctx)
}

fn take_destroyed_pool_unquoted(cur: &mut Cur<'_>, ctx: &Ctx) -> Option<DestroyedPool> {
    let mut probe = *cur;
    if let Some(tribe) = ctx.names.take_tribe(&mut probe)
        && probe.eat("フォロワー")
    {
        *cur = probe;
        return Some(DestroyedPool::Followers(tribe));
    }
    // 「自分のフォロワー」 (no tribe).
    if probe.eat("フォロワー") {
        *cur = probe;
        return Some(DestroyedPool::Followers(Tribes::NONE));
    }
    let mut highest_cost = false;
    let mut max_cost = None;
    if probe.eat("元のコスト") {
        if probe.eat("最大の") {
            highest_cost = true;
        } else {
            max_cost = Some(probe.take_u8()?);
            probe.eat("以下の").then_some(())?;
        }
    }
    let _ = probe.eat("、");
    let last_words = take_parts(&mut probe, &[LAST_WORDS, HAS]);
    probe.eat("アミュレット").then_some(())?;
    if !highest_cost && max_cost.is_none() && !last_words {
        // 「自分のアミュレット」（フィルター無し）は別の効果。
        return None;
    }
    *cur = probe;
    Some(DestroyedPool::Amulets {
        max_cost,
        last_words,
        highest_cost,
    })
}

/// 「このバトル中に破壊された自分の（タイプ・）フォロワーからランダムn枚／n種類と同名のカード1枚ずつを（非公開で）自分の手札に加える」 → `Effect::AddDestroyedCopies`。
/// 「…アミュレットから…を自分の場に出す」 → `Effect::SummonDestroyedAmulets`。
pub(super) fn rule_destroyed_this_battle(
    cur: &mut Cur<'_>,
    _body: &mut Body,
    ctx: &Ctx,
) -> Option<Effect> {
    cur.eat(DESTROYED_THIS_BATTLE).then_some(())?;
    let pool = take_destroyed_pool(cur, ctx)?;
    cur.eat("からランダム").then_some(())?;
    let count = cur.take_u8()?;
    let distinct = if cur.eat("種類") {
        true
    } else {
        cur.eat("枚").then_some(())?;
        false
    };
    cur.eat(SAME_NAME_ONE).then_some(())?;
    let _ = cur.eat("ずつ");
    cur.eat("を").then_some(())?;
    let hidden = cur.eat("非公開で");
    let to_hand = cur.eat("自分の手札に加える");
    if !to_hand {
        cur.eat("自分の場に出す").then_some(())?;
    }
    fin(cur).then_some(())?;
    let _ = hidden;
    match (pool, to_hand) {
        (DestroyedPool::Followers(tribe), true) => Some(Effect::AddDestroyedCopies {
            tribe,
            count,
            distinct,
        }),
        (
            DestroyedPool::Amulets {
                max_cost,
                last_words,
                highest_cost,
            },
            false,
        ) => Some(Effect::SummonDestroyedAmulets {
            max_cost: max_cost.unwrap_or(255),
            last_words,
            count,
            distinct,
            highest_cost,
        }),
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
    fn the_destroyed_this_battle_wordings() {
        // フォロワーはコピーとして手札へ、アミュレットは場に出る。
        let names = Names {
            tribes: vec![("試験用のタイプ".to_string(), Tribes::PUPPETRY)],
            ..Default::default()
        };
        let copies = [
            DESTROYED_THIS_BATTLE,
            "試験用のタイプ・フォロワー",
            FROM,
            RANDOM,
            "2",
            "種類",
            SAME_NAME_ONE,
            "ずつ",
            WO,
            FACE_DOWN,
            OWN,
            INTO_HAND,
            ADDS,
            "。",
        ]
        .concat();
        assert_eq!(
            sentence(&copies, &names, CardKind::Spell),
            Effect::AddDestroyedCopies {
                tribe: Tribes::PUPPETRY,
                count: 2,
                distinct: true,
            }
        );
        let amulets = [
            DESTROYED_THIS_BATTLE,
            "「",
            ORIGINAL_COST,
            "2",
            "以下の、",
            LAST_WORDS,
            HAS,
            AMULET,
            "」",
            FROM,
            RANDOM,
            "2",
            "種類",
            SAME_NAME_ONE,
            "ずつ",
            WO,
            OWN,
            INTO_FIELD,
            "出す",
            "。",
        ]
        .concat();
        assert_eq!(
            sentence(&amulets, &Names::default(), CardKind::Spell),
            Effect::SummonDestroyedAmulets {
                max_cost: 2,
                last_words: true,
                count: 2,
                distinct: true,
                highest_cost: false,
            }
        );
        let highest = [
            DESTROYED_THIS_BATTLE,
            HIGHEST_ORIGINAL_COST,
            AMULET,
            FROM,
            RANDOM,
            "1",
            "枚",
            SAME_NAME_ONE,
            WO,
            OWN,
            INTO_FIELD,
            "出す",
            "。",
        ]
        .concat();
        assert_eq!(
            sentence(&highest, &Names::default(), CardKind::Spell),
            Effect::SummonDestroyedAmulets {
                max_cost: 255,
                last_words: false,
                count: 1,
                distinct: false,
                highest_cost: true,
            }
        );
    }

    #[test]
    fn the_destroyed_highest_cost_follower_is_added_to_the_deck() {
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
                    DESTROYED_THIS_BATTLE,
                    HIGHEST_ORIGINAL_COST,
                    FOLLOWER,
                    FROM,
                    RANDOM,
                    "1",
                    "枚",
                    SAME_NAME_ONE,
                    WO,
                    FACE_DOWN,
                    OWN,
                    INTO_DECK,
                    ADDS,
                    "。",
                ]
                .concat(),
                &names,
                spell,
            ),
            Effect::AddDestroyedHighestCostToDeck
        );
        // 「2枚」はこの形ではない。
        unread(
            &[
                DESTROYED_THIS_BATTLE,
                HIGHEST_ORIGINAL_COST,
                FOLLOWER,
                FROM,
                RANDOM,
                "2",
                "枚",
                SAME_NAME_ONE,
                WO,
                FACE_DOWN,
                OWN,
                INTO_DECK,
                ADDS,
                "。",
            ]
            .concat(),
            &names,
            spell,
        );
    }

    #[test]
    fn the_destroyed_followers_are_summoned() {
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
                    DESTROYED_THIS_BATTLE,
                    FOLLOWER,
                    FROM,
                    RANDOM,
                    "4",
                    "種類",
                    SAME_NAME_ONE,
                    "ずつ",
                    WO,
                    OWN,
                    INTO_FIELD,
                    "出す",
                    "。",
                ]
                .concat(),
                &names,
                spell,
            ),
            Effect::SummonDestroyedFollowers {
                count: 4,
                distinct: true,
            }
        );
        // 相手のフォロワーはこの形ではない。
        unread(
            &[
                THIS_BATTLE,
                DESTROYED,
                ENEMY,
                FOLLOWER,
                FROM,
                RANDOM,
                "4",
                "種類",
                SAME_NAME_ONE,
                "ずつ",
                WO,
                OWN,
                INTO_FIELD,
                "出す",
                "。",
            ]
            .concat(),
            &names,
            spell,
        );
    }
}
