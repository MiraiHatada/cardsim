//! 「…ではなく…」の置き換えと、それが前の段にすること。

use super::fin;
use crate::parse::body::Body;
use crate::parse::cursor::Cur;
use cardsim_core::effect::Target;
use cardsim_core::{ChoiceFilter, Cond, Effect, EvolveKind, Value};

/// 「…ではなく…」の文が、それまでの能力について変えるもの。
#[derive(Clone, Copy)]
enum Replacement {
    /// 「2ダメージではなく4ダメージ。」「2回復ではなく4回復。」
    Value { old: u8, new: u8, damage: bool },
    /// 「2枚ではなく4枚。」「1回ではなく3回。」：何枚か・何回か。
    Count { old: u8, new: u8 },
    /// 「1枚を選ぶのではなくすべて。」「1つを選ぶのではなくすべて。」
    All,
    /// 「+2/+2ではなく+3/+3。」：「…は+a/+bする」の2つのスタッツ。
    Stats { old: (i32, i32), new: (i32, i32) },
    /// 「進化するのではなく超進化する。」
    SuperEvolve,
}

/// 「2ダメージではなく4ダメージ。」とその類：同じ能力の前の段の値・枚数・回数・対象を、スクリプトがそう書くように書き換える。
///
/// 文面の「…ではなく…」は1つの条件に2つの答えなので、条件を1度だけ読む段にする。
/// 値（ダメージと回復）と、枚数・回数が `Value` の欄にある効果（`Summon`・`AddToHand`・`Draw`）は `Value::when`。
/// 回数（`Repeat`）は `RepeatX`、`Value` 以外の欄が違うとき（攻撃力と体力・進化の種類・ランダムな対象の枚数）は `IfElse` にする。
/// どの形もスクリプトが使う形。
/// この判断は置き換えを読んだここでしかできず、由来を失った効果の対（相補的なだけの2つの `If`）からは決められない（別々の文は2回判定する）。
pub(in crate::parse) fn try_instead(
    cur: &mut Cur<'_>,
    body: &mut Body,
    cond: &Cond,
) -> Option<Applied> {
    let mut probe = *cur;
    let replacement = parse_replacement(&mut probe)?;
    let applied = apply_replacement(body, cond, &replacement)?;
    *cur = probe;
    Some(applied)
}

/// 置き換えが前の段に何をしたか。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::parse) enum Applied {
    /// 前の段の値・枚数・回数・選択をその場で書き換えた（段は増えない）。
    InPlace,
    /// 前の段の選択を空にし、置き換えた効果を新しい段として足した（「…1枚を選ぶのではなくすべて」）。
    AddsStep,
}

/// 文字列が「…ではなく…」の1文だけでできているか（見出しの行の判別）。
pub(in crate::parse) fn is_replacement_only(text: &str) -> bool {
    let mut cur = Cur::new(text);
    cur.skip_ws();
    parse_replacement(&mut cur).is_some() && cur.done()
}

fn parse_replacement(cur: &mut Cur<'_>) -> Option<Replacement> {
    if cur.eat("進化するのではなく超進化する") {
        return fin(cur).then_some(Replacement::SuperEvolve);
    }
    if let Some(stats) = parse_stats_replacement(cur) {
        return Some(stats);
    }
    let old = cur.take_u8()?;
    if cur.eat("ダメージではなく") {
        let new = cur.take_u8()?;
        cur.eat("ダメージ").then_some(())?;
        return fin(cur).then_some(Replacement::Value {
            old,
            new,
            damage: true,
        });
    }
    if cur.eat("回復ではなく") {
        let new = cur.take_u8()?;
        cur.eat("回復").then_some(())?;
        return fin(cur).then_some(Replacement::Value {
            old,
            new,
            damage: false,
        });
    }
    if cur.eat("枚ではなく") {
        let new = cur.take_u8()?;
        cur.eat("枚").then_some(())?;
        return fin(cur).then_some(Replacement::Count { old, new });
    }
    if cur.eat("回ではなく") {
        let new = cur.take_u8()?;
        cur.eat("回").then_some(())?;
        return fin(cur).then_some(Replacement::Count { old, new });
    }
    if cur.eat("枚を選ぶのではなくすべて") || cur.eat("つを選ぶのではなくすべて")
    {
        return fin(cur).then_some(Replacement::All);
    }
    None
}

/// スタッツの置き換え（バフの数値を後の文が変える）：能力がすでに持つバフの2つのスタッツと、新しい2つのスタッツ。
fn parse_stats_replacement(cur: &mut Cur<'_>) -> Option<Replacement> {
    let mut probe = *cur;
    if !probe.eat("+") {
        return None;
    }
    let old_atk = probe.take_u8()?;
    probe.eat("/+").then_some(())?;
    let old_life = probe.take_u8()?;
    probe.eat("ではなく+").then_some(())?;
    let new_atk = probe.take_u8()?;
    probe.eat("/+").then_some(())?;
    let new_life = probe.take_u8()?;
    let _ = probe.eat("する");
    if !fin(&mut probe) {
        return None;
    }
    *cur = probe;
    Some(Replacement::Stats {
        old: (i32::from(old_atk), i32::from(old_life)),
        new: (i32::from(new_atk), i32::from(new_life)),
    })
}

fn apply_replacement(body: &mut Body, cond: &Cond, replacement: &Replacement) -> Option<Applied> {
    match *replacement {
        Replacement::Value { old, new, damage } => {
            let old = i32::from(old);
            let value = Value::when(cond.clone(), i32::from(new), old);
            let rewrite = |effect: &Effect| -> Option<Effect> {
                match effect {
                    Effect::Damage(target, Value::Const(v)) if damage && *v == old => {
                        Some(Effect::Damage(target.clone(), value.clone()))
                    }
                    // 「…に3ダメージを割りふる」の「3ダメージではなく6ダメージ」。
                    Effect::SplitDamage(target, Value::Const(v)) if damage && *v == old => {
                        Some(Effect::SplitDamage(target.clone(), value.clone()))
                    }
                    Effect::Heal(target, Value::Const(v)) if !damage && *v == old => {
                        Some(Effect::Heal(target.clone(), value.clone()))
                    }
                    _ => None,
                }
            };
            rewrite_in_steps(&mut body.steps, rewrite, true).then_some(Applied::InPlace)
        }
        Replacement::Count { old, new } => {
            let rewrite = |effect: &Effect| -> Option<Effect> {
                if count_of(effect)? != old {
                    return None;
                }
                // 枚数・回数が `Value` の欄にある効果は、条件を1度だけ読む1つの欄（`Value::when`・`RepeatX`）にする。
                let count = Value::when(cond.clone(), i32::from(new), i32::from(old));
                if let Some(folded) = with_value_count(effect, count) {
                    return Some(folded);
                }
                // 素の数（ランダムな対象の枚数など）は `Value` を収める欄が無いので、2文目を条件1回の1段（`IfElse`）にする。
                Some(Effect::IfElse(
                    cond.clone(),
                    Box::new(with_count(effect, new)?),
                    Box::new(effect.clone()),
                ))
            };
            if rewrite_in_steps(&mut body.steps, rewrite, false) {
                return Some(Applied::InPlace);
            }
            // 選択の「1枚ではなく2枚」：何枚選ぶか。
            let choice = body.choices.last_mut()?;
            if !matches!(choice.count, Value::Const(n) if n == i32::from(old)) {
                return None;
            }
            choice.count = Value::when(cond.clone(), i32::from(new), i32::from(old));
            Some(Applied::InPlace)
        }
        Replacement::Stats { old, new } => {
            // 「+2/+2ではなく+3/+3。」：スクリプトは2つの支流を `IfElse` で書く（`Buff` のスタッツは素の数なので `Value::when` を収める欄が無い）。
            let rewrite = |effect: &Effect| -> Option<Effect> {
                let Effect::Buff(target, atk, life) = effect else {
                    return None;
                };
                if (*atk, *life) != old {
                    return None;
                }
                Some(Effect::IfElse(
                    cond.clone(),
                    Box::new(Effect::Buff(target.clone(), new.0, new.1)),
                    Box::new(effect.clone()),
                ))
            };
            rewrite_in_steps(&mut body.steps, rewrite, false).then_some(Applied::InPlace)
        }
        Replacement::All => {
            let slot = body.choices.len().checked_sub(1)?;
            let choice = &mut body.choices[slot];
            // 【モード】：「すべて」は1つではなくすべての選択肢を選ぶ。
            if let ChoiceFilter::Mode(options) = choice.filter {
                choice.count = Value::when(cond.clone(), i32::from(options), 1);
                return Some(Applied::InPlace);
            }
            let all = all_target(&choice.filter)?;
            choice.count = Value::when(cond.clone(), 0, 1);
            if body.steps.is_empty() {
                return None;
            }
            // 「すべて」：前の段はそのまま、すべてのカードに働く条件付きのコピーを足す（条件が真なら選択は何も選ばないので、2つは重ならない）。
            let across_all: Vec<Effect> = body
                .steps
                .iter()
                .map(|effect| map_target(effect, slot, &all))
                .collect();
            let across_all = if across_all.len() == 1 {
                across_all.into_iter().next().expect("one step")
            } else {
                Effect::Seq(across_all)
            };
            body.steps
                .push(Effect::If(cond.clone(), Box::new(across_all)));
            Some(Applied::AddsStep)
        }
        Replacement::SuperEvolve => {
            let rewrite = |effect: &Effect| -> Option<Effect> {
                // 「…は進化する。…なら、進化するのではなく超進化する。」：2文目は1文目の進化の種類の置き換えなので、条件を1度だけ読む `IfElse` の段にする。
                let newer = match effect {
                    Effect::EvolveTargets(target, EvolveKind::Evolve) => {
                        Effect::EvolveTargets(target.clone(), EvolveKind::SuperEvolve)
                    }
                    _ => return None,
                };
                Some(Effect::IfElse(
                    cond.clone(),
                    Box::new(newer),
                    Box::new(effect.clone()),
                ))
            };
            rewrite_in_steps(&mut body.steps, rewrite, true).then_some(Applied::InPlace)
        }
    }
}

/// 選択のフィルターの「すべて」を表す唯一の対象。
fn all_target(filter: &ChoiceFilter) -> Option<Target> {
    Some(match filter {
        ChoiceFilter::EnemyFollower => Target::EnemyFollowers,
        ChoiceFilter::EnemyFollowerLifeAtMost(n) => Target::EnemyFollowersLifeAtMost(*n),
        ChoiceFilter::EnemyDamagedFollower => Target::EnemyDamagedFollowers,
        ChoiceFilter::AllyFollower => Target::AllyFollowers,
        ChoiceFilter::AllyFollowerOfTribe(tribe) => Target::AllyFollowersOfTribe(*tribe),
        _ => return None,
    })
}

/// 選択枠 `slot` を `all` にした同じ効果。
fn map_target(effect: &Effect, slot: usize, all: &Target) -> Effect {
    let swap = |t: &Target| {
        if matches!(t, Target::Chosen(s) if *s == slot) {
            (*all).clone()
        } else {
            t.clone()
        }
    };
    match effect {
        Effect::Damage(t, v) => Effect::Damage(swap(t), v.clone()),
        Effect::SplitDamage(t, v) => Effect::SplitDamage(swap(t), v.clone()),
        Effect::Destroy(t) => Effect::Destroy(swap(t)),
        Effect::Banish(t) => Effect::Banish(swap(t)),
        Effect::ReturnToHand(t) => Effect::ReturnToHand(swap(t)),
        Effect::Buff(t, a, l) => Effect::Buff(swap(t), *a, *l),
        Effect::BuffX(t, a, l) => Effect::BuffX(swap(t), a.clone(), l.clone()),
        Effect::Heal(t, v) => Effect::Heal(swap(t), v.clone()),
        Effect::HealToFull(t) => Effect::HealToFull(swap(t)),
        Effect::Grant(to, gift) => Effect::Grant(swap(to), gift.clone()),
        Effect::Lose(t, kw) => Effect::Lose(swap(t), *kw),
        Effect::ModifyCost(t, d) => Effect::ModifyCost(swap(t), *d),
        Effect::SetCost(t, c) => Effect::SetCost(swap(t), *c),
        other => other.clone(),
    }
}

/// 枚数・回数が `Value` の欄にある効果の、その欄を `count` にした同じ効果。
/// 回数は「…を1回行う」の繰り返しなので `RepeatX` にする。`Value` を収める欄が無い効果では `None`（呼び出し側が `IfElse` にする）。
fn with_value_count(effect: &Effect, count: Value) -> Option<Effect> {
    Some(match effect {
        Effect::Summon(id, _) => Effect::Summon(*id, count),
        Effect::SummonForOpponent(id, _) => Effect::SummonForOpponent(*id, count),
        Effect::AddToHand(id, _) => Effect::AddToHand(*id, count),
        Effect::Draw(_) => Effect::Draw(count),
        Effect::Repeat(_, inner) => Effect::RepeatX(count, inner.clone()),
        _ => return None,
    })
}

fn count_of(effect: &Effect) -> Option<u8> {
    Some(match effect {
        Effect::Summon(_, n)
        | Effect::SummonForOpponent(_, n)
        | Effect::AddToHand(_, n)
        | Effect::Draw(n) => const_u8(n)?,
        Effect::AddToDeck(_, n) | Effect::DrawFiltered(_, n) | Effect::Repeat(n, _) => *n,
        // 「…からランダム1枚に3ダメージ。1枚ではなく3枚。」：対象の中のランダムな選択の枚数。
        Effect::Damage(t, _)
        | Effect::Destroy(t)
        | Effect::Banish(t)
        | Effect::Buff(t, _, _)
        | Effect::Heal(t, _) => count_of_random_target(t)?,
        _ => return None,
    })
}

/// 対象に含まれるランダムな選択枚数を固定値で保持している場合に返す。
fn count_of_random_target(target: &Target) -> Option<u8> {
    Some(match target {
        Target::RandomEnemyFollowers(n)
        | Target::RandomAllyFollowers(n)
        | Target::RandomAllySuperEvolved(n)
        | Target::RandomEnemyMaxAtk(n)
        | Target::RandomEnemyFollowersWith(_, n)
        | Target::RandomAllyNamed(_, n)
        | Target::RandomAllyWhere(_, n)
        | Target::RandomOtherFollowers(n)
        | Target::RandomAllyWithLastWords(n)
        | Target::RandomEnemyFollowersExceptEngaged(n) => *n,
        Target::RandomEnemyFollowersNotChosen(_, n) => *n,
        _ => return None,
    })
}

fn with_random_target(target: &Target, n: u8) -> Option<Target> {
    Some(match target {
        Target::RandomEnemyFollowers(_) => Target::RandomEnemyFollowers(n),
        Target::RandomAllyFollowers(_) => Target::RandomAllyFollowers(n),
        Target::RandomAllySuperEvolved(_) => Target::RandomAllySuperEvolved(n),
        Target::RandomEnemyMaxAtk(_) => Target::RandomEnemyMaxAtk(n),
        Target::RandomEnemyFollowersWith(kw, _) => Target::RandomEnemyFollowersWith(*kw, n),
        Target::RandomAllyNamed(id, _) => Target::RandomAllyNamed(*id, n),
        Target::RandomAllyWhere(filter, _) => Target::RandomAllyWhere(*filter, n),
        Target::RandomOtherFollowers(_) => Target::RandomOtherFollowers(n),
        Target::RandomAllyWithLastWords(_) => Target::RandomAllyWithLastWords(n),
        Target::RandomEnemyFollowersExceptEngaged(_) => {
            Target::RandomEnemyFollowersExceptEngaged(n)
        }
        Target::RandomEnemyFollowersNotChosen(slot, _) => {
            Target::RandomEnemyFollowersNotChosen(*slot, n)
        }
        _ => return None,
    })
}

/// `u8` の範囲の素の数値である `Value`。
fn const_u8(value: &Value) -> Option<u8> {
    match value {
        Value::Const(n) => u8::try_from(*n).ok(),
        _ => None,
    }
}

fn with_count(effect: &Effect, n: u8) -> Option<Effect> {
    let count = Value::Const(i32::from(n));
    Some(match effect {
        Effect::Summon(id, _) => Effect::Summon(*id, count),
        Effect::SummonForOpponent(id, _) => Effect::SummonForOpponent(*id, count),
        Effect::AddToHand(id, _) => Effect::AddToHand(*id, count),
        Effect::AddToDeck(id, _) => Effect::AddToDeck(*id, n),
        Effect::Draw(_) => Effect::Draw(count),
        Effect::DrawFiltered(filter, _) => Effect::DrawFiltered(filter.clone(), n),
        Effect::Repeat(_, inner) => Effect::Repeat(n, inner.clone()),
        Effect::Damage(t, v) => Effect::Damage(with_random_target(t, n)?, v.clone()),
        Effect::Destroy(t) => Effect::Destroy(with_random_target(t, n)?),
        Effect::Banish(t) => Effect::Banish(with_random_target(t, n)?),
        Effect::Buff(t, atk, life) => Effect::Buff(with_random_target(t, n)?, *atk, *life),
        Effect::Heal(t, v) => Effect::Heal(with_random_target(t, n)?, v.clone()),
        _ => return None,
    })
}

/// 段（と `Seq` の段）を後ろから書き換える。
/// `every` が立っていれば `rewrite` が認めるすべての段（対称な「XとYに2ダメージ」の「2ダメージではなく4ダメージ。」は両方を変える）、そうでなければ最後の1つだけ。
fn rewrite_in_steps(
    steps: &mut [Effect],
    rewrite: impl Fn(&Effect) -> Option<Effect>,
    every: bool,
) -> bool {
    let mut changed = false;
    for step in steps.iter_mut().rev() {
        if let Effect::Seq(inner) = step {
            for effect in inner.iter_mut().rev() {
                if let Some(new) = rewrite(effect) {
                    *effect = new;
                    changed = true;
                    if !every {
                        return true;
                    }
                }
            }
            continue;
        }
        if let Some(new) = rewrite(step) {
            *step = new;
            changed = true;
            if !every {
                return true;
            }
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::test_support::*;
    use crate::parse::*;

    #[test]
    fn a_repeat_count_is_one_judgement() {
        // 「「…」を1回行う。…なら、1回ではなく2回。」は、置き換えを読んだ文法が条件を1回だけ読む `RepeatX` にする。
        let effect = sentence(
            "「自分のデッキから1枚を引く。」を1回行う。\n【エンハンス_4】1回ではなく2回。",
            &Names::default(),
            CardKind::Spell,
        );
        assert_eq!(
            effect,
            Effect::RepeatX(
                Value::when(Cond::Enhanced(4), 2, 1),
                Box::new(Effect::Draw(1.into())),
            )
        );
    }

    #[test]
    fn a_replacement_inside_the_arm_before_it() {
        // 「…なら、3回復。…なら、3回復ではなく4回復。」：2つ目の条件の「ではなく」が前の支流の最後の段を変えるので、支流は `Value::when` を値に持つ1段のまま。
        let effect = sentence(
            &format!(
                "{}自分のリーダーを3回復。{}3回復ではなく4回復。",
                evolved_condition(),
                super_evolved_condition()
            ),
            &Names::default(),
            CardKind::Follower,
        );
        assert_eq!(
            effect,
            Effect::If(
                Cond::OwnEvolvedFollower,
                Box::new(Effect::Heal(
                    Target::OwnLeader,
                    Value::when(Cond::OwnSuperEvolvedFollower, 4, 3)
                ))
            )
        );
    }

    #[test]
    fn a_number_inside_a_random_target_is_one_judgement() {
        // ランダムな選択の枚数を後の文が置き換える形は、条件を1度だけ読む1段になる。対象は `RandomEnemyFollowers` のままで、枚数だけが変わる。
        let effect = sentence(
            "相手の場のフォロワーからランダム2枚に6ダメージ。【エンハンス_7】2枚ではなく4枚。",
            &Names::default(),
            CardKind::Spell,
        );
        assert_eq!(
            effect,
            Effect::IfElse(
                Cond::Enhanced(7),
                Box::new(Effect::Damage(
                    Target::RandomEnemyFollowers(4),
                    Value::Const(6)
                )),
                Box::new(Effect::Damage(
                    Target::RandomEnemyFollowers(2),
                    Value::Const(6)
                )),
            )
        );
    }

    #[test]
    fn replacements() {
        let cases = [
            (
                "2ダメージではなく4ダメージ。",
                Some(Replacement::Value {
                    old: 2,
                    new: 4,
                    damage: true,
                }),
            ),
            (
                "1回復ではなく2回復。",
                Some(Replacement::Value {
                    old: 1,
                    new: 2,
                    damage: false,
                }),
            ),
            (
                "2枚ではなく4枚。",
                Some(Replacement::Count { old: 2, new: 4 }),
            ),
            (
                "1回ではなく3回。",
                Some(Replacement::Count { old: 1, new: 3 }),
            ),
            (
                "進化するのではなく超進化する。",
                Some(Replacement::SuperEvolve),
            ),
        ];
        for (text, expected) in cases {
            let mut cur = Cur::new(text);
            let parsed = parse_replacement(&mut cur);
            assert_eq!(
                discriminant(parsed.as_ref()),
                discriminant(expected.as_ref()),
                "{text}"
            );
        }
        let mut cur = Cur::new("1枚を選ぶのではなくすべて。");
        assert!(matches!(
            parse_replacement(&mut cur),
            Some(Replacement::All)
        ));
    }

    fn discriminant(replacement: Option<&Replacement>) -> &'static str {
        match replacement {
            Some(Replacement::Value { .. }) => "value",
            Some(Replacement::Count { .. }) => "count",
            Some(Replacement::Stats { .. }) => "stats",
            Some(Replacement::All) => "all",
            Some(Replacement::SuperEvolve) => "super",
            None => "none",
        }
    }

    #[test]
    fn a_count_replacement_is_one_judgement() {
        let cond = Cond::Enhanced(4);
        // 枚数が `Value` の欄にある効果（引く）は `Value::when` にする。
        let mut body = Body::new(Vars::default());
        body.steps.push(Effect::Draw(Value::Const(1)));
        assert_eq!(
            apply_replacement(&mut body, &cond, &Replacement::Count { old: 1, new: 2 }),
            Some(Applied::InPlace)
        );
        assert_eq!(
            body.assemble(),
            Effect::Draw(Value::when(cond.clone(), 2, 1))
        );
        // 回数は `RepeatX` にする（「…を1回行う。…なら、1回ではなく2回。」）。
        let mut body = Body::new(Vars::default());
        body.steps
            .push(Effect::Repeat(1, Box::new(Effect::Draw(Value::Const(1)))));
        assert_eq!(
            apply_replacement(&mut body, &cond, &Replacement::Count { old: 1, new: 2 }),
            Some(Applied::InPlace)
        );
        assert_eq!(
            body.assemble(),
            Effect::RepeatX(
                Value::when(cond.clone(), 2, 1),
                Box::new(Effect::Draw(Value::Const(1))),
            )
        );
        // キーワードを持つ相手フォロワーからランダムな1枚に3ダメージを与える文で、エンハンスは枚数を3枚に置き換える。
        // 置き換わるのは枚数だけで、対象の種類（キーワード）は残る。素の数の欄は `Value` を収めないので、条件を1度だけ読む `IfElse` の1段にする。
        let ward = Target::RandomEnemyFollowersWith(Keywords::WARD, 1);
        let effect = Effect::Damage(ward, Value::Const(3));
        let mut body = Body::new(Vars::default());
        body.steps.push(effect.clone());
        assert_eq!(
            apply_replacement(&mut body, &cond, &Replacement::Count { old: 1, new: 3 }),
            Some(Applied::InPlace)
        );
        assert_eq!(
            body.assemble(),
            Effect::IfElse(
                cond,
                Box::new(Effect::Damage(
                    Target::RandomEnemyFollowersWith(Keywords::WARD, 3),
                    Value::Const(3)
                )),
                Box::new(effect),
            )
        );
    }
}
