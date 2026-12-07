//! キーワード・文・【信仰】を与える規則と、失わせる規則。

use super::fin;
use super::readers::GrantItems;
use super::readers::UNREAD_OPTION_REVEAL;
use super::readers::grant_items_effect;
use super::readers::is_random_pick;
use super::readers::take_grant_items;
use super::readers::take_keywords;
use crate::parse::body::Body;
use crate::parse::cursor::Cur;
use crate::parse::pronoun::take_target;
use crate::parse::{Ctx, Effect, Keywords, Target, keyword_of};

/// 「受ける1以上のダメージを0にする。」：リーダーの盾の行。
/// エンジンではリーダーの効果（`Effect::ShieldOwnLeaderUntilOpponentTurnEnd`）で、ユニットのキーワードではないので [`SPECIAL_KEYWORD_LINES`] には入れない。
const DAMAGE_SHIELD_LINE: &str = "受ける1以上のダメージを0にする。";

/// 「これは【A】【B】【C】からランダム2つの能力を持つ。」 → キーワードごとの選択肢の `Effect::RandomOptions`（(card:10603110)）。
pub(super) fn rule_random_keywords(
    cur: &mut Cur<'_>,
    body: &mut Body,
    ctx: &Ctx,
) -> Option<Effect> {
    let target = take_target(cur, body, ctx)?;
    cur.eat("は").then_some(())?;
    let mut options = Vec::new();
    while cur.peek("【") {
        options.push(Effect::Grant(target.clone(), keyword_of(cur.take_tag()?)?));
    }
    cur.eat("からランダム").then_some(())?;
    let n = cur.take_u8()?;
    cur.eat("つの能力を持つ").then_some(())?;
    fin(cur).then_some(())?;
    (usize::from(n) < options.len()).then_some(Effect::RandomOptions(
        UNREAD_OPTION_REVEAL,
        n,
        options,
    ))
}

/// 「自分の信仰は「…」を持つ。」 → `Effect::GrantFaith(n)`。
/// 引用した能力は `AbilityHome::Faith` の雛形としてカードの能力の後ろに足す（`Ctx::remember_faith`）。
/// 引用の中の文が読めなければ規則は一致しない（未読のまま。帰属を条件で代用しない）。
pub(super) fn rule_grant_faith(cur: &mut Cur<'_>, _body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    cur.eat("自分の信仰は").then_some(())?;
    let text = cur.take_quoted()?;
    cur.eat("を持つ").then_some(())?;
    fin(cur).then_some(())?;
    let index = ctx.remember_faith(text)?;
    Some(Effect::GrantFaith(index))
}

pub(super) fn rule_grant(cur: &mut Cur<'_>, body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    let opponent_turn_end = cur.eat("相手のターン終了まで、");
    let turn_end = !opponent_turn_end && cur.eat("ターン終了まで、");
    let mut targets = vec![take_target(cur, body, ctx)?];
    // 「それとこれは【突進】を持つ。」：1つの文の複数の対象が、同じものを持つ（文面の順）。
    while cur.eat("と") {
        targets.push(take_target(cur, body, ctx)?);
    }
    if !cur.eat("は") && !cur.eat("を") {
        return None;
    }
    // リーダー自身の盾とバリアはユニットのキーワードではないので、対象が1つのときだけその形にする。
    let single = if targets.len() == 1 {
        targets.first().cloned()
    } else {
        None
    };
    // 相手のターン終了まで自分のリーダーが受けるダメージを0にする文は、エンジンではリーダー自身の盾で、ユニットのキーワードではない（`Effect::ShieldOwnLeaderUntilOpponentTurnEnd`）。
    if opponent_turn_end && single == Some(Target::OwnLeader) {
        let mut probe = *cur;
        if let Some(text) = probe.take_quoted()
            && text == DAMAGE_SHIELD_LINE
            && probe.eat("を持つ")
        {
            fin(&mut probe).then_some(())?;
            *cur = probe;
            return Some(Effect::ShieldOwnLeaderUntilOpponentTurnEnd);
        }
    }
    let items = take_grant_items(cur, ctx)?;
    cur.eat("を持つ").then_some(())?;
    fin(cur).then_some(())?;
    // 「自分のリーダーは【バリア】を持つ」はエンジンではリーダー自身のフラグ（`Effect::GrantLeaderBarrier`）で、ユニットのキーワードではない。
    if items.texts.is_empty()
        && !opponent_turn_end
        && !turn_end
        && single == Some(Target::OwnLeader)
        && items.keywords == Keywords::BARRIER
    {
        return Some(Effect::GrantLeaderBarrier);
    }
    if !items.texts.is_empty() {
        // 「」の文はこのカードが与える能力。
        // 「ターン終了まで」の形は無い。
        if opponent_turn_end || turn_end {
            return None;
        }
        let mut steps = Vec::new();
        for target in &targets {
            steps.extend(grant_items_steps(target, &items));
        }
        return Some(match steps.len() {
            1 => steps.into_iter().next().expect("one step"),
            _ => Effect::Seq(steps),
        });
    }
    if items.keywords == Keywords::NONE {
        return None;
    }
    let mut steps: Vec<Effect> = targets
        .into_iter()
        .map(|target| {
            if opponent_turn_end {
                Effect::GrantUntilOpponentTurnEnd(target, items.keywords)
            } else if turn_end {
                Effect::GrantUntilEndOfTurn(target, items.keywords)
            } else {
                Effect::Grant(target, items.keywords)
            }
        })
        .collect();
    Some(match steps.len() {
        1 => steps.remove(0),
        _ => Effect::Seq(steps),
    })
}

/// 1つの対象に与えるものの段。「」の文とキーワードを2つ以上与えるとき、ランダムな選択は段ごとに選び直さないよう先に `Remember` する。
fn grant_items_steps(target: &Target, items: &GrantItems) -> Vec<Effect> {
    let mut steps = Vec::new();
    let mut target = target.clone();
    if (items.texts.len() + usize::from(items.keywords != Keywords::NONE)) > 1
        && is_random_pick(&target)
    {
        steps.push(Effect::Remember(target.clone()));
        target = Target::Remembered;
    }
    steps.extend(grant_items_effect(&target, items));
    steps
}

pub(super) fn rule_lose(cur: &mut Cur<'_>, body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    let target = take_target(cur, body, ctx)?;
    if cur.eat("は能力すべてを失う") {
        return fin(cur).then_some(Effect::LoseAbilities(target));
    }
    cur.eat("は").then_some(())?;
    if cur.eat("【ラストワード】を失う") {
        return fin(cur).then_some(Effect::LoseLastWords(target));
    }
    let kw = take_keywords(cur)?;
    cur.eat("を失う").then_some(())?;
    fin(cur).then_some(Effect::Lose(target, kw))
}

#[cfg(test)]
mod tests {
    use crate::parse::parts::*;
    use crate::parse::test_support::*;
    use crate::parse::*;
    use cardsim_core::OptionReveal;
    use std::collections::HashMap;

    #[test]
    fn the_leader_barrier_is_its_own_effect() {
        // 「自分のリーダーは【バリア】を持つ」：リーダーのフラグで、ユニットのキーワードではない。
        let effect = sentence(
            "自分のリーダーは【バリア】を持つ。",
            &Names::default(),
            CardKind::Amulet,
        );
        assert_eq!(effect, Effect::GrantLeaderBarrier);
        // リーダーの他のキーワードも付与。
        let effect = sentence(
            "自分のリーダーは【守護】を持つ。",
            &Names::default(),
            CardKind::Amulet,
        );
        assert_eq!(effect, Effect::Grant(Target::OwnLeader, Keywords::WARD));
    }

    #[test]
    fn two_targets_of_one_grant_are_two_steps_in_text_order() {
        // 「それとこれは【突進】を持つ。」：1つの文の複数の対象に同じものを持たせる。
        // 「それ」は出したカード、「これ」はカード自身。
        let names = Names {
            cards: HashMap::from([("試験用のカード".to_string(), CardId::new(5550002))]),
            ..Default::default()
        };
        let text = [
            "【ファンファーレ】",
            "『試験用のカード』",
            ONE_CARD,
            WO,
            OWN,
            INTO_FIELD,
            "出す。",
            "それとこれは【突進】を持つ。",
        ]
        .concat();
        let mut abilities = abilities(&text, &names, CardKind::Follower);
        crate::morph::best_shape_abilities(&mut abilities);
        assert_eq!(abilities.len(), 1);
        assert_eq!(
            abilities[0].effect,
            Effect::Seq(vec![
                Effect::Summon(CardId::new(5550002), Value::Const(1)),
                Effect::Grant(Target::Summoned, Keywords::RUSH),
                Effect::Grant(Target::This, Keywords::RUSH),
            ])
        );
    }

    #[test]
    fn random_keywords_are_options_of_grants() {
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
                "これは【疾走】【必殺】【威圧】からランダム2つの能力を持つ。",
                &names,
                spell
            ),
            Effect::RandomOptions(
                OptionReveal::Owner,
                2,
                vec![
                    Effect::Grant(Target::This, Keywords::STORM),
                    Effect::Grant(Target::This, Keywords::BANE),
                    Effect::Grant(Target::This, Keywords::INTIMIDATE),
                ],
            )
        );
        // 選ぶ数が選択肢より多い文は読まない。
        unread(
            "これは【疾走】【必殺】からランダム2つの能力を持つ。",
            &names,
            spell,
        );
    }

    #[test]
    fn the_leftmost_follower_of_a_class_gets_the_keyword() {
        let names = Names {
            cards: HashMap::from([
                ("試験用のα".to_string(), CardId::new(5550021)),
                ("試験用のβ".to_string(), CardId::new(5550023)),
            ]),
            classes: vec![("ロイヤル".to_string(), Class::Sword)],
            ..Default::default()
        };
        let spell = CardKind::Spell;
        // 【モード】の左から1枚と、発生源がフォロワーでないときの「すべて」。
        assert_eq!(
            sentence(
                &[
                    OWN,
                    FIELD_OF,
                    "ロイヤル",
                    "・",
                    FOLLOWER,
                    "左から",
                    ONE_CARD,
                    "は",
                    "【バリア】",
                    HAS,
                    "。",
                ]
                .concat(),
                &names,
                spell,
            ),
            Effect::Grant(
                Target::LeftmostAllyFollowerOfClass(Class::Sword),
                Keywords::BARRIER,
            )
        );
    }
}
