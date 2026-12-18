//! 攻撃力と体力を変える規則。

use super::fin;
use super::readers::grant_items_effect;
use super::readers::remember_pick;
use super::readers::take_grant_items;
use super::readers::take_signed;
use super::readers::take_value;
use crate::parse::body::Body;
use crate::parse::cursor::Cur;
use crate::parse::noun::{NKind, Zone, take_np};
use crate::parse::parts::{ATTACK, DOUBLE_STATS, LIFE, THIS_OF, WO, take_parts};
use crate::parse::pronoun::take_target;
use crate::parse::{Ctx, Effect, Target, Until, Value};

/// 「…は攻撃力nになる。」「…は体力nになる。」 → `Effect::SetStats`。
/// 攻撃力・体力を指定値へ設定する。加算ではない。
pub(super) fn rule_set_stats(cur: &mut Cur<'_>, body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    let target = take_target(cur, body, ctx)?;
    cur.eat("は").then_some(())?;
    let mut atk = None;
    let mut life = None;
    loop {
        if atk.is_none() && cur.eat("攻撃力") {
            atk = Some(take_value(cur, body)?);
        } else if life.is_none() && cur.eat("体力") {
            life = Some(take_value(cur, body)?);
        } else {
            return None;
        }
        if atk.is_some() && life.is_some() {
            break;
        }
        if !cur.eat("、") && !cur.eat("と") && !cur.eat("/") {
            break;
        }
    }
    cur.eat("になる").then_some(())?;
    fin(cur).then_some(())?;
    Some(Effect::SetStats { target, atk, life })
}

/// 「これの攻撃力と体力を入れ替える。」 → `Effect::SwapStats(This)`（手札のカード）。
pub(super) fn rule_swap_stats(cur: &mut Cur<'_>, _body: &mut Body, _ctx: &Ctx) -> Option<Effect> {
    take_parts(cur, &[THIS_OF, ATTACK, "と", LIFE, WO, "入れ替える"]).then_some(())?;
    fin(cur).then_some(Effect::SwapStats(Target::This))
}

pub(super) fn rule_buff_then_grant(
    cur: &mut Cur<'_>,
    body: &mut Body,
    ctx: &Ctx,
) -> Option<Effect> {
    // それとこれに同じバフを与えて【突進】を持たせる文：各対象が両方の変更を文面の順に受ける。
    let mut targets = vec![take_target(cur, body, ctx)?];
    while cur.eat("と") {
        targets.push(take_target(cur, body, ctx)?);
    }
    if !cur.eat("は") && !cur.eat("を") {
        return None;
    }
    let atk = take_signed(cur)?;
    cur.eat("/").then_some(())?;
    let life = take_signed(cur)?;
    cur.eat("して").then_some(())?;
    let items = take_grant_items(cur, ctx)?;
    cur.eat("を持つ").then_some(())?;
    fin(cur).then_some(())?;
    let mut steps = Vec::new();
    for target in targets {
        // 1つの文の2段が働くランダムな選択は先に覚える（`Remember` と `Target::Remembered`）：もう一度解決すると別のカードに当たる。
        let (first, remembered) = remember_pick(&target);
        if let Some(first) = first {
            steps.push(first);
        }
        steps.push(Effect::Buff(remembered.clone(), atk, life));
        steps.extend(grant_items_effect(&remembered, &items, Until::Permanent));
    }
    Some(Effect::Seq(steps))
}

pub(super) fn rule_buff_leftmost(
    cur: &mut Cur<'_>,
    _body: &mut Body,
    _ctx: &Ctx,
) -> Option<Effect> {
    cur.eat("自分の場のフォロワー左から").then_some(())?;
    let n = cur.take_u8()?;
    cur.eat("枚は").then_some(())?;
    let atk = take_signed(cur)?;
    cur.eat("/").then_some(())?;
    let life = take_signed(cur)?;
    cur.eat("する").then_some(())?;
    fin(cur).then_some(Effect::Buff(Target::LeftmostAllyFollowers(n), atk, life))
}

pub(super) fn rule_buff(cur: &mut Cur<'_>, body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    let until_turn_end = cur.eat("ターン終了まで、");
    // 自分のデッキのフォロワーすべてを強化する形：デッキへのバフで、それ自身の効果。
    let mut probe = *cur;
    if let Some(np) = take_np(&mut probe, ctx)
        && np.zone == Zone::Deck
        && np.all
        && np.kind == NKind::Follower
        && probe.eat("は")
    {
        let atk = take_signed(&mut probe)?;
        probe.eat("/").then_some(())?;
        let life = take_signed(&mut probe)?;
        probe.eat("する").then_some(())?;
        fin(&mut probe).then_some(())?;
        *cur = probe;
        return Some(Effect::BuffDeckFollowers(atk, life));
    }
    // 「それとこれは+2/+0する。」：1つの文の複数の対象が同じだけ変わる（文面の順。スクリプトは対象ごとに1段）。
    let mut targets = vec![take_target(cur, body, ctx)?];
    while cur.eat("と") {
        targets.push(take_target(cur, body, ctx)?);
    }
    if !cur.eat("は") && !cur.eat("を") {
        return None;
    }
    // 攻撃力または体力の増減量がXなら `Effect::BuffX` とし、固定値は `Const` で表す。
    // `BuffX` は1つの対象だけを取るので、Xの形は対象が1つのときだけ読む。
    if targets.len() == 1
        && let Some(effect) = take_buff_x(cur, &targets[0], body)
    {
        return Some(effect);
    }
    let atk = take_signed(cur)?;
    cur.eat("/").then_some(())?;
    let life = take_signed(cur)?;
    cur.eat("する").then_some(())?;
    fin(cur).then_some(())?;
    if until_turn_end {
        Some(if targets.len() == 1 {
            Effect::BuffUntilEndOfTurn(targets.pop().expect("one"), atk)
        } else {
            Effect::Seq(
                targets
                    .into_iter()
                    .map(|target| Effect::BuffUntilEndOfTurn(target, atk))
                    .collect(),
            )
        })
    } else if targets.len() == 1 {
        Some(Effect::Buff(targets.pop().expect("one"), atk, life))
    } else {
        Some(Effect::Seq(
            targets
                .into_iter()
                .map(|target| Effect::Buff(target, atk, life))
                .collect(),
        ))
    }
}

/// 「+X/+0する」「+0/+Xする」「+X/+Xする」「-0/-Xする」「+X/+Yする」 → `Effect::BuffX`。
/// どちらの半分もX・Yでない（素の「+1/+1する」は `Effect::Buff`）か、X・Yに定義が無ければ `None`。
fn take_buff_x(cur: &mut Cur<'_>, target: &Target, body: &Body) -> Option<Effect> {
    let mut probe = *cur;
    let (atk, atk_is_x) = take_half_or_value(&mut probe, body)?;
    probe.eat("/").then_some(())?;
    let (life, life_is_x) = take_half_or_value(&mut probe, body)?;
    probe.eat("する").then_some(())?;
    fin(&mut probe).then_some(())?;
    if !atk_is_x && !life_is_x {
        return None;
    }
    *cur = probe;
    Some(Effect::BuffX(target.clone(), atk, life))
}

/// 攻撃力または体力の増減量。符号付きの数かXかYを読む（Yは「X/Yは…」の2つ目）。
fn take_half_or_value(cur: &mut Cur<'_>, body: &Body) -> Option<(Value, bool)> {
    let mut negative = false;
    if cur.eat("-") || cur.eat("−") {
        negative = true;
    } else {
        let _ = cur.eat("+");
    }
    let variable = if cur.eat("X") {
        body.value_of_x()
    } else if cur.eat("Y") {
        body.value_of_y()
    } else {
        None
    };
    if let Some(value) = variable {
        return Some((
            if negative {
                Value::Neg(Box::new(value))
            } else {
                value
            },
            true,
        ));
    }
    let n = i32::from(cur.take_u8()?);
    // 「-0」は0：スクリプトは `Neg(Const(0))` ではなく `Const(0)` と書く。
    Some((
        if negative && n != 0 {
            Value::Const(-n)
        } else {
            Value::Const(n)
        },
        false,
    ))
}

/// 自分の場のフォロワーすべての攻撃力と体力を2倍にする文 → `Effect::DoubleStats` （(card:10233312) の【土の秘術_10】）。
pub(super) fn rule_double_stats(cur: &mut Cur<'_>, body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    let target = take_target(cur, body, ctx)?;
    cur.eat(DOUBLE_STATS).then_some(())?;
    fin(cur).then_some(Effect::DoubleStats(target))
}

#[cfg(test)]
mod tests {
    use crate::parse::parts::*;
    use crate::parse::test_support::*;
    use crate::parse::*;
    use std::collections::HashMap;

    #[test]
    fn a_buff_with_x_in_one_half() {
        // 攻撃力の増加量だけをXとして扱う。
        let text = [
            "【ファンファーレ】",
            "これは+X/+0する。",
            "Xは",
            OWN,
            "【コンボ】である。",
        ]
        .concat();
        let one_half = abilities(&text, &Names::default(), CardKind::Follower);
        assert_eq!(
            one_half[0].effect,
            Effect::BuffX(Target::This, Value::Combo, Value::Const(0))
        );
        let text = [
            "【ファンファーレ】",
            "これは+X/+Xする。",
            "Xは",
            OWN,
            FIELD_OF,
            OTHER,
            CARD,
            "の枚数である。",
        ]
        .concat();
        let both = abilities(&text, &Names::default(), CardKind::Follower);
        assert_eq!(
            both[0].effect,
            Effect::BuffX(
                Target::This,
                Value::OtherAllyCardCount,
                Value::OtherAllyCardCount
            )
        );
        // Xの無い「+1/+1する」は `Buff` のまま。
        let plain = abilities(
            "【ファンファーレ】これは+1/+1する。",
            &Names::default(),
            CardKind::Follower,
        );
        assert_eq!(plain[0].effect, Effect::Buff(Target::This, 1, 1));
    }

    #[test]
    fn a_random_pick_that_several_steps_use_is_remembered() {
        // 「…からランダム2枚は-3/-0して【守護】を持つ。」：2つの段は同じカードに働く必要があるので、選択を先に覚える。
        let effect = sentence(
            "自分の場のフォロワーからランダム2枚は-3/-0して【守護】を持つ。",
            &Names::default(),
            CardKind::Crest,
        );
        assert_eq!(
            effect,
            Effect::Seq(vec![
                Effect::Remember(Target::RandomAllyFollowers(2)),
                Effect::Buff(Target::Remembered, -3, 0),
                Effect::Grant(Target::Remembered, Keywords::WARD.into()),
            ])
        );
    }

    #[test]
    fn stats_are_set_rather_than_added() {
        // 相手の場のフォロワーすべての攻撃力を、加算ではなく6にする《カードQ&A:10361120》。
        let effect = sentence(
            "相手の場のフォロワーすべては攻撃力6になる。",
            &Names::default(),
            CardKind::Follower,
        );
        assert_eq!(
            effect,
            Effect::SetStats {
                target: Target::EnemyFollowers,
                atk: Some(Value::Const(6)),
                life: None,
            }
        );
    }

    #[test]
    fn the_other_followers_of_a_class_are_buffed() {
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
                    FIELD_OF,
                    "ロイヤル",
                    "・",
                    FOLLOWER,
                    ALL,
                    "は+1/+1する。"
                ]
                .concat(),
                &names,
                spell
            ),
            Effect::Buff(Target::OtherAllyFollowersOfClass(Class::Sword), 1, 1)
        );
        // 発生源がフォロワーなら、発生源自身を含むので同じ対象にしない。
        unread(
            &[
                OWN,
                FIELD_OF,
                "ロイヤル",
                "・",
                FOLLOWER,
                ALL,
                "は+1/+1する。",
            ]
            .concat(),
            &names,
            CardKind::Follower,
        );
    }

    #[test]
    fn the_stats_of_all_followers_are_doubled() {
        let names = Names::default();
        // 攻撃力/体力を2倍にする。
        let double = [OWN, FIELD_OF, FOLLOWER, ALL, DOUBLE_STATS, "。"].concat();
        assert_eq!(
            sentence(&double, &names, CardKind::Spell),
            Effect::DoubleStats(Target::AllyFollowers)
        );
        // 似ているが、3倍と、フォロワー1枚の2倍は読まない。
        unread(
            &[
                OWN,
                FIELD_OF,
                FOLLOWER,
                ALL,
                "は攻撃力/体力が3倍になる",
                "。",
            ]
            .concat(),
            &names,
            CardKind::Spell,
        );
        unread(
            &[OWN, FIELD_OF, FOLLOWER, "1枚", DOUBLE_STATS, "。"].concat(),
            &names,
            CardKind::Spell,
        );
    }
}
