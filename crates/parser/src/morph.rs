//! パーサー固有の構造をスクリプトと照合するために変換する。
//! スクリプトには適用しない。カードID・カード名による個別処理はしない。
//!
//! 規則ごとに、`Effect` 一般の同値変換か、パーサーが作る形だけに掛けてよい補正かが違う。
//! 掛けてよいのは、前提がパーサーの読みから決まるときだけ。
//!
//! `Effect` 一般の同値変換:
//!
//! - C：入れ子の `Seq` を平坦化し、空の段と単一要素の `Seq` を除く。
//!   `Seq` は段を順に働かせるだけで、まとまり（「それ」）や条件の判定を作らないので、入れ子は段の並びと同じ。
//!
//! パーサーが作る条件のスコープの補正（任意の効果に対する同値変換ではない）:
//!
//! - D：内側の条件が外側を含意する場合、内側の条件付きの段を外へ出す。
//!   含意する組（【奥義】の10と15、【エンハンス_n】の大小）では、内側が成り立てば外側も成り立ち、ゲージとエンハンスは解決中に減らないので、外へ出しても働く段は変わらない。
//! - E：末尾の条件が外側の否定になっている場合、文面上の並列条件として外へ出す。
//!   元の木構造と等価ではない（外側が偽なら、出した段は働くが元の木構造は何もしない）。
//!   文面が「Aなら、…。Aでないなら、…。」のときに、条件が後ろまで包む読みを直すためだけの規則。
//!
//! 条件を1回だけ読む段（`Value::when`・`RepeatX`・`IfElse`）は、置き換え（「NではなくM」）を読んだ文法が作る（`parse::rules` の `apply_replacement`）。
//! 由来はその場でしか分からないので、相補的なだけの2つの `If`（「Aなら、…。Aでないなら、…。」）からは畳まない。

use cardsim_core::{Ability, Cond, Effect};

/// 各能力の効果を変換する。
pub(crate) fn best_shape_abilities(abilities: &mut [Ability]) {
    for ability in abilities {
        let effect = std::mem::replace(&mut ability.effect, Effect::Seq(Vec::new()));
        ability.effect = best_shape(effect);
    }
}

/// 効果を平坦化し、条件のスコープを補正して再度平坦化する。
pub(crate) fn best_shape(effect: Effect) -> Effect {
    let effect = flatten(effect);
    flatten(unfold_complement(unfold_implied(effect)))
}

/// 比較のために同じトリガーの能力をまとめた後の木構造に掛ける整理。
pub(crate) fn best_shape_after_merge(effect: Effect) -> Effect {
    let effect = flatten(effect);
    flatten(unfold_complement(unfold_implied(effect)))
}

/// 規則C：`Seq` の中の `Seq` の段を外側へ入れ、空の `Seq` の段を消し、1段の `Seq` をその段自身にする。
fn flatten(effect: Effect) -> Effect {
    let effect = map_children(effect, &mut flatten);
    let Effect::Seq(steps) = effect else {
        return effect;
    };
    let mut out = Vec::with_capacity(steps.len());
    for step in steps {
        match step {
            Effect::Seq(inner) => out.extend(inner),
            other => out.push(other),
        }
    }
    match out.len() {
        1 => out.pop().expect("one step"),
        _ => Effect::Seq(out),
    }
}

/// 規則E。パーサーが外側の支流の末尾へ入れた否定条件を、後続の独立した条件へ戻す。
/// これは文面の条件スコープの補正であり、入力の任意の効果と出力が等価であるという意味ではない。
fn unfold_complement(effect: Effect) -> Effect {
    let effect = map_children(effect, &mut unfold_complement);
    let Effect::If(cond, inner) = effect else {
        return effect;
    };
    let complement = match &cond {
        Cond::Not(other) => (**other).clone(),
        other => Cond::Not(Box::new(other.clone())),
    };
    let mut steps = match *inner {
        Effect::Seq(steps) => steps,
        other => return Effect::If(cond, Box::new(other)),
    };
    if steps.len() < 2 {
        return Effect::If(cond, Box::new(Effect::Seq(steps)));
    }
    let last = steps.pop().expect("two or more steps");
    let Effect::If(inner_cond, body) = last else {
        steps.push(last);
        return Effect::If(cond, Box::new(Effect::Seq(steps)));
    };
    if inner_cond != complement {
        steps.push(Effect::If(inner_cond, body));
        return Effect::If(cond, Box::new(Effect::Seq(steps)));
    }
    let prefix = match steps.len() {
        1 => steps.pop().expect("one step"),
        _ => Effect::Seq(steps),
    };
    Effect::Seq(vec![
        Effect::If(cond, Box::new(prefix)),
        Effect::If(inner_cond, body),
    ])
}

/// 規則D：`If(outer, Seq([…prefix, If(inner, X)]))` で `inner` が `outer` を含意するとき → `Seq([If(outer, prefix), If(inner, X)])`。
fn unfold_implied(effect: Effect) -> Effect {
    let effect = map_children(effect, &mut unfold_implied);
    let Effect::If(cond, inner) = effect else {
        return effect;
    };
    let mut steps = match *inner {
        Effect::Seq(steps) => steps,
        other => return Effect::If(cond, Box::new(other)),
    };
    if steps.len() < 2 {
        return Effect::If(cond, Box::new(Effect::Seq(steps)));
    }
    let last = steps.pop().expect("two or more steps");
    let Effect::If(inner_cond, body) = last else {
        steps.push(last);
        return Effect::If(cond, Box::new(Effect::Seq(steps)));
    };
    if !crate::compare::implies(&cond, &inner_cond) {
        steps.push(Effect::If(inner_cond, body));
        return Effect::If(cond, Box::new(Effect::Seq(steps)));
    }
    let prefix = match steps.len() {
        1 => steps.pop().expect("one step"),
        _ => Effect::Seq(steps),
    };
    Effect::Seq(vec![
        Effect::If(cond, Box::new(prefix)),
        Effect::If(inner_cond, body),
    ])
}

/// `effect` の直中にある効果に `f` を適用する（パーサー側の書き換えが共有するたどり方）。
pub(crate) fn map_children(effect: Effect, f: &mut impl FnMut(Effect) -> Effect) -> Effect {
    match effect {
        Effect::Seq(steps) => Effect::Seq(steps.into_iter().map(&mut *f).collect()),
        Effect::Modes(steps) => Effect::Modes(steps.into_iter().map(&mut *f).collect()),
        Effect::InTurn(steps) => Effect::InTurn(steps.into_iter().map(&mut *f).collect()),
        Effect::NextUnusedOption(steps) => {
            Effect::NextUnusedOption(steps.into_iter().map(&mut *f).collect())
        }
        Effect::RandomUnusedOption(steps) => {
            Effect::RandomUnusedOption(steps.into_iter().map(&mut *f).collect())
        }
        Effect::RandomOptions(reveal, n, steps) => {
            Effect::RandomOptions(reveal, n, steps.into_iter().map(&mut *f).collect())
        }
        Effect::If(cond, inner) => Effect::If(cond, Box::new(f(*inner))),
        Effect::IfElse(cond, then, otherwise) => {
            Effect::IfElse(cond, Box::new(f(*then)), Box::new(f(*otherwise)))
        }
        Effect::Afterwards(inner) => Effect::Afterwards(Box::new(f(*inner))),
        Effect::OncePerTurn(inner) => Effect::OncePerTurn(Box::new(f(*inner))),
        Effect::Repeat(n, inner) => Effect::Repeat(n, Box::new(f(*inner))),
        Effect::PayFaith { cost, then } => Effect::PayFaith {
            cost,
            then: Box::new(f(*then)),
        },
        Effect::Necromancy { cost, then } => Effect::Necromancy {
            cost,
            then: Box::new(f(*then)),
        },
        Effect::EarthRite { cost, then } => Effect::EarthRite {
            cost,
            then: Box::new(f(*then)),
        },
        Effect::PayPp { cost, then } => Effect::PayPp {
            cost,
            then: Box::new(f(*then)),
        },
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cardsim_core::Value;
    use cardsim_core::effect::Target;

    fn heal(value: i32) -> Effect {
        Effect::Heal(Target::OwnLeader, Value::Const(value))
    }

    #[test]
    fn nested_and_empty_seqs_are_flattened() {
        let effect = Effect::Seq(vec![
            Effect::Seq(vec![heal(1), heal(2)]),
            Effect::Seq(vec![Effect::Seq(Vec::new())]),
            heal(3),
        ]);
        assert_eq!(
            best_shape(effect),
            Effect::Seq(vec![heal(1), heal(2), heal(3)])
        );
        // 1段の `Seq` はその段自身。
        assert_eq!(
            best_shape(Effect::Seq(vec![Effect::Seq(vec![heal(4)])])),
            heal(4)
        );
    }

    #[test]
    fn an_implied_condition_leaves_the_nested_if() {
        // 【奥義】10の `If` が【解放奥義】15の `If` を包む形は、2つの段に開く。
        let effect = Effect::If(
            Cond::GaugeAtLeast(10),
            Box::new(Effect::Seq(vec![
                Effect::EvolveTargets(Target::This, cardsim_core::EvolveKind::Evolve),
                Effect::If(Cond::GaugeAtLeast(15), Box::new(heal(3))),
            ])),
        );
        assert_eq!(
            best_shape(effect),
            Effect::Seq(vec![
                Effect::If(
                    Cond::GaugeAtLeast(10),
                    Box::new(Effect::EvolveTargets(
                        Target::This,
                        cardsim_core::EvolveKind::Evolve
                    ))
                ),
                Effect::If(Cond::GaugeAtLeast(15), Box::new(heal(3))),
            ])
        );
    }

    #[test]
    fn a_condition_that_does_not_imply_the_inner_one_stays_nested() {
        let effect = Effect::If(
            Cond::Overflow,
            Box::new(Effect::Seq(vec![
                heal(1),
                Effect::If(Cond::OwnTurn, Box::new(heal(2))),
            ])),
        );
        assert_eq!(best_shape(effect.clone()), effect);
    }

    #[test]
    fn a_complementary_pair_of_ifs_keeps_two_judgements() {
        // 相補的な2つの `If` は、前の段が条件の答えを変えうるので1回の判定にまとめない。
        // 条件を1度だけ読む段は、文面の「…ではなく…」を読んだ文法だけが作る。
        let cond = Cond::OwnLeaderLifeAtMost(10);
        let effect = Effect::Seq(vec![
            Effect::If(cond.clone(), Box::new(heal(2))),
            Effect::If(Cond::Not(Box::new(cond)), Box::new(heal(1))),
        ]);
        assert_eq!(best_shape(effect.clone()), effect);
        assert_eq!(best_shape_after_merge(effect.clone()), effect);
    }
}
