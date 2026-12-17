//! スクリプトの効果の構造を調査し、条件や値の表現を点検するための候補を報告する。
//! 入れ子・繰り返し・条件の重複などを検出するが、ソースは書き換えない。
//! 候補の採否は公式の文面と照合し、処理の段数・順序・区切りを維持して判断する。

use std::collections::{BTreeMap, BTreeSet};

use cardsim_core::{Ability, CardId, Cond, Effect, Value};

use crate::check::check_one;
use crate::compare::{self, Verdict};
use crate::markup::Markup;
use crate::parse;
use crate::selection::{Selection, TargetCard, load, scope_line, selected};

/// 見つかった形の種類。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum Kind {
    /// `If(c1, If(c2, X))`：`If` の直中に別の `If`（間に段が無い）。
    /// 2回の条件の判定を1回にするのは `Cond::And` だが、core には無い。
    NestedIf,
    /// 1つの `Seq` の中で隣り合う2段 `If(c, A)` と `If(c, B)`：条件を2回読んでいる。2段を1つの `Seq` にまとめれば、1つの `If` で済む。
    SameConditionPair,
    /// 1つの `Seq` の中で同じ条件の `If` が離れている：間の段が、1つの `If` が同じ時点で条件を読めるか（条件を変えられないか）を決める。
    SameConditionFar,
    /// `If(c, Seq([…, If(c, B)]))`：自分の本体の中で同じ条件をもう一度読む（前の段が `c` の読むものを変えうる）。
    ConditionRechecked,
    /// 隣り合う2段が同じプログラム（`Damage(t, 1)` が2つ）：文面が1つの段で「2回」と言うなら、それは `Repeat` 1つ。
    DuplicatedSteps,
    /// 1段だけの `Seq`：その段だけと同じプログラム。
    SingleStepSeq,
    /// `Repeat(1, X)`：`X` と同じプログラム。
    RepeatOne,
    /// `RepeatX(Value::Const(n), X)`：`Repeat(n, X)` と同じプログラム。
    ConstantRepeatX,
    /// `Not(Not(c))`：`c` と同じ条件。
    DoubleNot,
    /// `Value::If(c, a, a)`：`a` と同じ値。
    SameArmsValue,
    /// `Repeat(n, X)`／`RepeatX(v, X)` で、`X` がカード1枚か1点を作るもの（`Summon(c, 1.into())`・`AddToHand(c, 1.into())`・`Buff(…, 1)`・`Draw(1.into())` など）。
    /// どちらが正しいかは文面が決める：「1枚を出す」の繰り返しは繰り返しのまま、1つの段の「X枚を出す」は効果の中に回数を持つ（`Value` の欄）。
    RepeatedSingleton,
    /// 効果が1段だけの `If`、または1段だけの `Repeat`／`RepeatX` の能力：その段と同じ。
    WrapperOnly,
    /// `Seq` の中の `Seq` の段（同じ段の並びが1段深くなっただけ。文面の文のまとまりはプログラムの段ではない）。
    NestedSeq,
    /// 空の `Seq` の段（`Seq([])`）。何も解決しない。
    EmptySeq,
    /// `If(outer, Seq([…, If(inner, X)]))` で `inner` が `outer` を含意する（【奥義】の10と【解放奥義】の15、【エンハンス_n】のn）。
    /// 内側の `If` は外側の `Seq` の次の段にできる（スクリプトはそう書く）。
    ImpliedNested,
    /// 選択の回数に `If(c, n, 0)`、効果全体に `If(c, …)` の条件が掛かっている：効果全体の条件は、同じ条件を2回読んでいる。
    RedundantGuard,
}

impl Kind {
    pub(crate) const ALL: [Kind; 16] = [
        Kind::NestedIf,
        Kind::SameConditionPair,
        Kind::SameConditionFar,
        Kind::ConditionRechecked,
        Kind::DuplicatedSteps,
        Kind::SingleStepSeq,
        Kind::RepeatOne,
        Kind::ConstantRepeatX,
        Kind::DoubleNot,
        Kind::SameArmsValue,
        Kind::RepeatedSingleton,
        Kind::WrapperOnly,
        Kind::NestedSeq,
        Kind::EmptySeq,
        Kind::ImpliedNested,
        Kind::RedundantGuard,
    ];

    /// 集計の表のための短いID。
    pub(crate) fn key(self) -> &'static str {
        match self {
            Kind::NestedIf => "nested_if",
            Kind::SameConditionPair => "same_condition",
            Kind::SameConditionFar => "same_condition_far",
            Kind::ConditionRechecked => "rechecked",
            Kind::DuplicatedSteps => "duplicated",
            Kind::SingleStepSeq => "single_step_seq",
            Kind::RepeatOne => "repeat_one",
            Kind::ConstantRepeatX => "const_repeat_x",
            Kind::DoubleNot => "double_not",
            Kind::SameArmsValue => "same_arms_value",
            Kind::RepeatedSingleton => "repeat_one_card",
            Kind::WrapperOnly => "wrapper_only",
            Kind::NestedSeq => "nested_seq",
            Kind::EmptySeq => "empty_seq",
            Kind::ImpliedNested => "implied_nested",
            Kind::RedundantGuard => "redundant_guard",
        }
    }

    /// 調査の出力の節の見出し。
    pub(crate) fn title(self) -> &'static str {
        match self {
            Kind::NestedIf => "an If directly inside an If (no step between)",
            Kind::SameConditionPair => "neighbouring Ifs with the same condition",
            Kind::SameConditionFar => "Ifs with the same condition further apart",
            Kind::ConditionRechecked => "the same condition read again inside its own If",
            Kind::DuplicatedSteps => "neighbouring steps that are the same program",
            Kind::SingleStepSeq => "a Seq of one step",
            Kind::RepeatOne => "Repeat(1, …)",
            Kind::ConstantRepeatX => "RepeatX(Value::Const(n), …)",
            Kind::DoubleNot => "Not(Not(…))",
            Kind::SameArmsValue => "Value::If(c, a, a)",
            Kind::RepeatedSingleton => "a repeat around an effect that makes one card",
            Kind::WrapperOnly => "a wrapper around a single step",
            Kind::NestedSeq => "a Seq inside a Seq",
            Kind::EmptySeq => "an empty Seq",
            Kind::ImpliedNested => "an If nested in an If whose condition implies it",
            Kind::RedundantGuard => "a choice guard repeated on the effect",
        }
    }

    /// この種類のカードがどうなるか、またはまだ変えられない理由。
    pub(crate) fn proposal(self) -> &'static str {
        match self {
            Kind::NestedIf => "`Cond::And(c1, c2)` (needs a new Cond variant: the plan decides)",
            Kind::SameConditionPair => "one `If(c, Seq([A, B]))` (CARD only)",
            Kind::SameConditionFar => {
                "one `If(c, Seq([…A…, B]))` if the steps between cannot change `c` (CARD only)"
            }
            Kind::ConditionRechecked => {
                "one `If(c, Seq([A, B]))` if the step before cannot change `c` (CARD only)"
            }
            Kind::DuplicatedSteps => "one `Repeat(2, X)` if the text says one stage (CARD only)",
            Kind::SingleStepSeq => "the step alone (CARD only)",
            Kind::RepeatOne => "the step alone (CARD only)",
            Kind::ConstantRepeatX => "`Repeat(n, X)` (CARD only)",
            Kind::DoubleNot => "the inner condition (CARD only)",
            Kind::SameArmsValue => "the value (CARD only)",
            Kind::RepeatedSingleton => {
                "the count inside the effect (`Summon(c, X)`: a `Value` field) if the \
                 text says 「X枚を出す」; the repeat stays if it says 「1枚を出す」×n"
            }
            Kind::WrapperOnly => "the step alone (CARD only)",
            Kind::NestedSeq => "the steps of both `Seq`s in one `Seq` (CARD only)",
            Kind::EmptySeq => "drop the empty step (CARD only)",
            Kind::ImpliedNested => "`Seq([If(outer, …), If(inner, X)])` (CARD only)",
            Kind::RedundantGuard => "the count guard alone (CARD only)",
        }
    }
}

/// スクリプト内で検出した構造の位置。
#[derive(Clone, Debug)]
pub(crate) struct Finding {
    pub kind: Kind,
    pub card: CardId,
    pub name: String,
    pub ability: usize,
    /// 能力の効果の中のどこか（`Seq[i]`／`then` の段の道）。
    pub path: String,
    /// 部分木（または関係する対）を1行で。
    pub detail: String,
}

/// 1枚のカードのスクリプトの能力にある、すべての調べた形。
pub(crate) fn scan(id: CardId, name: &str, abilities: &[Ability]) -> Vec<Finding> {
    let mut out = Vec::new();
    for (index, ability) in abilities.iter().enumerate() {
        let path = "effect".to_string();
        if redundant_guard(ability) {
            finding(
                &mut out,
                Kind::RedundantGuard,
                id,
                name,
                index,
                &path,
                "count: If(c, n, 0) and the effect under If(c, …)".to_string(),
            );
        }
        walk(id, name, index, &path, &ability.effect, &mut out);
    }
    out
}

/// 選択数と、その選択対象だけに働く効果を同じ条件で制限しているか。
fn redundant_guard(ability: &Ability) -> bool {
    let Effect::If(cond, inner) = &ability.effect else {
        return false;
    };
    let [choice] = ability.choices.as_slice() else {
        return false;
    };
    let Value::If(count_cond, _, otherwise) = &choice.count else {
        return false;
    };
    count_cond.as_ref() == cond
        && matches!(**otherwise, Value::Const(0))
        && crate::compare::effect_only_uses_choice(inner, 0)
}

fn finding(
    out: &mut Vec<Finding>,
    kind: Kind,
    id: CardId,
    name: &str,
    ability: usize,
    path: &str,
    detail: String,
) {
    out.push(Finding {
        kind,
        card: id,
        name: name.to_string(),
        ability,
        path: path.to_string(),
        detail,
    });
}

fn walk(
    id: CardId,
    name: &str,
    ability: usize,
    path: &str,
    effect: &Effect,
    out: &mut Vec<Finding>,
) {
    // 節自身の値の欄：同じ2つの支流を持つ `Value::If` はその値自身。
    for value in values(effect) {
        walk_value(id, name, ability, path, value, out);
    }
    match effect {
        Effect::Seq(steps) => {
            if steps.is_empty() {
                finding(
                    out,
                    Kind::EmptySeq,
                    id,
                    name,
                    ability,
                    path,
                    "Seq([])".to_string(),
                );
            }
            if steps.len() == 1 {
                finding(
                    out,
                    Kind::SingleStepSeq,
                    id,
                    name,
                    ability,
                    path,
                    format!("Seq of one step: {}", short(&steps[0])),
                );
            }
            for (index, step) in steps.iter().enumerate() {
                if let Effect::Seq(inner_steps) = bare(step)
                    && !inner_steps.is_empty()
                {
                    finding(
                        out,
                        Kind::NestedSeq,
                        id,
                        name,
                        ability,
                        path,
                        format!("step {index} is a Seq of {} steps", inner_steps.len()),
                    );
                }
                if let Some(next) = steps.get(index + 1) {
                    if let (Effect::If(cond, then), Effect::If(other, otherwise)) =
                        (bare(step), bare(next))
                        && cond == other
                    {
                        finding(
                            out,
                            Kind::SameConditionPair,
                            id,
                            name,
                            ability,
                            path,
                            format!("If({cond:?}) twice: {} / {}", short(then), short(otherwise)),
                        );
                    }
                    if same_program(step, next) {
                        finding(
                            out,
                            Kind::DuplicatedSteps,
                            id,
                            name,
                            ability,
                            path,
                            format!(
                                "steps {} and {} are the same: {}",
                                index,
                                index + 1,
                                short(step)
                            ),
                        );
                    }
                }
                // 離れた条件をまとめるには、間の段によって判定結果が変化しないことを別途確認する必要がある。
                if let Effect::If(cond, _) = bare(step) {
                    for (later, other) in steps.iter().enumerate().skip(index + 2) {
                        let Effect::If(other_cond, _) = bare(other) else {
                            continue;
                        };
                        if other_cond != cond {
                            continue;
                        }
                        let between = steps[index + 1..later]
                            .iter()
                            .map(variant_name)
                            .collect::<Vec<_>>()
                            .join(", ");
                        finding(
                            out,
                            Kind::SameConditionFar,
                            id,
                            name,
                            ability,
                            path,
                            format!(
                                "If({cond:?}) at steps {index} and {later}, between: {between}"
                            ),
                        );
                    }
                }
                walk(
                    id,
                    name,
                    ability,
                    &format!("{path}.Seq[{index}]"),
                    step,
                    out,
                );
            }
        }
        Effect::If(cond, inner) => {
            if let Cond::Not(inner_cond) = cond
                && matches!(**inner_cond, Cond::Not(_))
            {
                finding(
                    out,
                    Kind::DoubleNot,
                    id,
                    name,
                    ability,
                    path,
                    format!("Not(Not({inner_cond:?}))"),
                );
            }
            match bare(inner) {
                Effect::If(inner_cond, _) => finding(
                    out,
                    Kind::NestedIf,
                    id,
                    name,
                    ability,
                    path,
                    format!("If({cond:?}, If({inner_cond:?}, …))"),
                ),
                Effect::Seq(steps) => {
                    if steps.len() >= 2
                        && let Some(Effect::If(inner_cond, _)) = steps.last()
                        && crate::compare::implies(cond, inner_cond)
                    {
                        finding(
                            out,
                            Kind::ImpliedNested,
                            id,
                            name,
                            ability,
                            path,
                            format!("If({cond:?}, Seq([…, If({inner_cond:?}, …)]))"),
                        );
                    }
                    if steps
                        .iter()
                        .skip(1)
                        .any(|step| matches!(bare(step), Effect::If(other, _) if other == cond))
                    {
                        finding(
                            out,
                            Kind::ConditionRechecked,
                            id,
                            name,
                            ability,
                            path,
                            format!("If({cond:?}, Seq([…, If({cond:?}, …)]))"),
                        );
                    }
                }
                _ => {}
            }
            if matches!(&**inner, Effect::Seq(steps) if steps.len() == 1) {
                finding(
                    out,
                    Kind::WrapperOnly,
                    id,
                    name,
                    ability,
                    path,
                    format!("If({cond:?}, Seq of one step)"),
                );
            }
            walk(id, name, ability, &format!("{path}.then"), inner, out);
        }
        Effect::Repeat(n, inner) => {
            if *n == 1 {
                finding(
                    out,
                    Kind::RepeatOne,
                    id,
                    name,
                    ability,
                    path,
                    format!("Repeat(1, {})", short(inner)),
                );
            }
            if let Some((what, count)) = single_count(bare(inner)) {
                finding(
                    out,
                    Kind::RepeatedSingleton,
                    id,
                    name,
                    ability,
                    path,
                    format!("Repeat({n}, {what}(…, {count}))"),
                );
            }
            if matches!(&**inner, Effect::Seq(steps) if steps.len() == 1) {
                finding(
                    out,
                    Kind::WrapperOnly,
                    id,
                    name,
                    ability,
                    path,
                    format!("Repeat({n}, {})", short(inner)),
                );
            }
            walk(id, name, ability, &format!("{path}.repeat"), inner, out);
        }
        Effect::RepeatX(value, inner) => {
            if let Value::Const(n) = value
                && *n != 1
            {
                finding(
                    out,
                    Kind::ConstantRepeatX,
                    id,
                    name,
                    ability,
                    path,
                    format!("RepeatX(Const({n}), {})", short(inner)),
                );
            }
            if let Some((what, count)) = single_count(bare(inner)) {
                finding(
                    out,
                    Kind::RepeatedSingleton,
                    id,
                    name,
                    ability,
                    path,
                    format!("RepeatX({value:?}, {what}(…, {count}))"),
                );
            }
            if matches!(&**inner, Effect::Seq(steps) if steps.len() == 1) {
                finding(
                    out,
                    Kind::WrapperOnly,
                    id,
                    name,
                    ability,
                    path,
                    format!("RepeatX(…, {})", short(inner)),
                );
            }
            walk(id, name, ability, &format!("{path}.repeat"), inner, out);
        }
        other => {
            for (index, child) in children(other).into_iter().enumerate() {
                walk(
                    id,
                    name,
                    ability,
                    &format!("{path}.child[{index}]"),
                    child,
                    out,
                );
            }
        }
    }
}

fn walk_value(
    id: CardId,
    name: &str,
    ability: usize,
    path: &str,
    value: &Value,
    out: &mut Vec<Finding>,
) {
    if let Value::If(_, then, otherwise) = value
        && then == otherwise
    {
        finding(
            out,
            Kind::SameArmsValue,
            id,
            name,
            ability,
            path,
            format!("Value::If(…, {then:?}, {otherwise:?})"),
        );
    }
    for child in value_children(value) {
        walk_value(id, name, ability, path, child, out);
    }
}

/// 効果の直中にある `Seq`／`Modes` などの段を、効果が解決する順に。
fn children(effect: &Effect) -> Vec<&Effect> {
    match effect {
        Effect::Seq(steps)
        | Effect::Modes(steps)
        | Effect::InTurn(steps)
        | Effect::NextUnusedOption(steps)
        | Effect::RandomUnusedOption(steps) => steps.iter().collect(),
        Effect::RandomOptions(_, _, steps) => steps.iter().collect(),
        Effect::If(_, inner) | Effect::Afterwards(inner) | Effect::OncePerTurn(inner) => {
            vec![inner]
        }
        Effect::Repeat(_, inner) | Effect::RepeatX(_, inner) => vec![inner],
        Effect::PayFaith { then, .. }
        | Effect::Necromancy { then, .. }
        | Effect::EarthRite { then, .. }
        | Effect::PayPp { then, .. } => vec![then],
        _ => Vec::new(),
    }
}

/// 効果自身が持つ `Value` の欄（子は別にたどる）。
fn values(effect: &Effect) -> Vec<&Value> {
    match effect {
        Effect::Damage(_, value)
        | Effect::SplitDamage(_, value)
        | Effect::Heal(_, value)
        | Effect::Spellboost(_, value)
        | Effect::DestroyRandomEnemyFollowers(value)
        | Effect::AddCountdown(value)
        | Effect::AddAllCrestCountdown(value) => vec![value],
        Effect::BuffX(_, atk, life) => vec![atk, life],
        Effect::SetStats { atk, life, .. } => atk.iter().chain(life.iter()).collect(),
        Effect::RepeatX(value, _) => vec![value],
        Effect::Summon(_, value)
        | Effect::SummonForOpponent(_, value)
        | Effect::AddToHand(_, value) => vec![value],
        _ => Vec::new(),
    }
}

/// 値の直中にある値。
fn value_children(value: &Value) -> Vec<&Value> {
    match value {
        Value::If(_, then, otherwise) => vec![then, otherwise],
        Value::Neg(inner) => vec![inner],
        _ => Vec::new(),
    }
}

/// 単一要素の `Seq` と1回の繰り返しを除き、効果の構造を比較する。
fn bare(effect: &Effect) -> &Effect {
    match effect {
        Effect::Seq(steps) if steps.len() == 1 => bare(&steps[0]),
        Effect::Repeat(1, inner) => bare(inner),
        Effect::RepeatX(Value::Const(1), inner) => bare(inner),
        other => other,
    }
}

/// カードの枚数や数値の変化量を1としている効果の種類と量を返す。
/// 繰り返しを効果内の個数へまとめられるかは文面と照合して判断する。
fn single_count(effect: &Effect) -> Option<(&'static str, u8)> {
    match effect {
        Effect::Summon(_, count) => Some(("Summon", const_u8(count)?)),
        Effect::SummonForOpponent(_, count) => Some(("SummonForOpponent", const_u8(count)?)),
        Effect::AddToHand(_, count) => Some(("AddToHand", const_u8(count)?)),
        Effect::AddToDeck(_, count) => Some(("AddToDeck", *count)),
        Effect::Draw(count) => Some(("Draw", const_u8(count)?)),
        Effect::DrawForOpponent(count) => Some(("DrawForOpponent", *count)),
        Effect::DrawFiltered(_, count) => Some(("DrawFiltered", *count)),
        Effect::RecoverPp(count) => Some(("RecoverPp", const_u8(count)?)),
        Effect::RecoverEp(count) => Some(("RecoverEp", *count)),
        Effect::RaiseMaxPp(count) => Some(("RaiseMaxPp", *count)),
        Effect::Reanimate(count) => Some(("Reanimate", *count)),
        Effect::AddCombo(count) => Some(("AddCombo", *count)),
        Effect::AddCemetery(count) => Some(("AddCemetery", *count)),
        Effect::AddGaugeToHand(count) => Some(("AddGaugeToHand", *count)),
        Effect::CopyToBoard(_, count) => Some(("CopyToBoard", const_u8(count)?)),
        _ => None,
    }
}

/// `u8` の範囲の素の数値である `Value`。
fn const_u8(value: &Value) -> Option<u8> {
    match value {
        Value::Const(n) => u8::try_from(*n).ok(),
        _ => None,
    }
}

/// `X` と `Y` が同じプログラム（`Seq` を平らにし、1段の `Seq` を除く）。
fn same_program(left: &Effect, right: &Effect) -> bool {
    crate::compare::normalize_effect(left.clone())
        == crate::compare::normalize_effect(right.clone())
}

/// 効果の `Debug` の最初の行を、読みやすい長さに切ったもの。
pub(crate) fn short(effect: &Effect) -> String {
    let text = format!("{effect:?}");
    match text.char_indices().nth(160) {
        Some((cut, _)) => format!("{}…", &text[..cut]),
        None => text,
    }
}

/// 能力の効果の最上位の段を短い名前で（同じ言い回しを別の木構造で書いたものをまとめるため）。
pub(crate) fn step_names(effect: &Effect) -> Vec<String> {
    match effect {
        Effect::Seq(steps) => steps.iter().map(variant_name).collect(),
        other => vec![variant_name(other)],
    }
}

fn variant_name(effect: &Effect) -> String {
    format!("{effect:?}")
        .split(['(', ' ', '{'])
        .next()
        .unwrap_or("?")
        .to_string()
}

/// スクリプトとパース結果の構造を調査し、差のある位置と形を出力する。ソースは書き換えない。
pub fn survey_mode(data: &str, selection: &Selection) {
    let (catalog, names, targets) = load(data);
    let cards = selected(&targets, &catalog, selection);
    println!("== probe survey ==");
    println!("scope: {}", scope_line(selection, &cards, &targets, None));

    let mut findings: Vec<Finding> = Vec::new();
    for card in &cards {
        findings.extend(scan(
            card.meta.def.id,
            &card.meta.def.name,
            &card.def.abilities,
        ));
    }
    let mut by_kind: BTreeMap<Kind, Vec<&Finding>> = BTreeMap::new();
    for finding in &findings {
        by_kind.entry(finding.kind).or_default().push(finding);
    }

    println!("\n-- scripts: the surveyed shapes --");
    for kind in Kind::ALL {
        let list = by_kind.get(&kind).map(Vec::as_slice).unwrap_or(&[]);
        let cards = list.iter().map(|f| f.card).collect::<BTreeSet<_>>().len();
        println!(
            "  {:<20} {:4} cards {:4} places",
            kind.key(),
            cards,
            list.len()
        );
    }
    for kind in Kind::ALL {
        let Some(list) = by_kind.get(&kind) else {
            continue;
        };
        println!("\n-- {} --", kind.title());
        println!("  proposal: {}", kind.proposal());
        for finding in list {
            println!(
                "  {:?} 《{}》 ability {} {}: {}",
                finding.card, finding.name, finding.ability, finding.path, finding.detail
            );
        }
    }

    // パーサーが完全に読めたカードの出力にある同じ形：`morph.rs` の規則がより良い形を書けばここが動き、平らなままのスクリプトは `check` に出る。
    println!("\n-- the parser's output (cards read completely) --");
    let mut parsed: Vec<Finding> = Vec::new();
    for card in &cards {
        let (_, failures, outcome) = check_one(card, &names);
        if !failures.is_empty() {
            continue;
        }
        parsed.extend(scan(
            card.meta.def.id,
            &card.meta.def.name,
            &outcome.card.abilities,
        ));
    }
    let mut parsed_kinds: BTreeMap<Kind, Vec<&Finding>> = BTreeMap::new();
    for finding in &parsed {
        parsed_kinds.entry(finding.kind).or_default().push(finding);
    }
    for kind in Kind::ALL {
        let list = parsed_kinds.get(&kind).map(Vec::as_slice).unwrap_or(&[]);
        let cards = list.iter().map(|f| f.card).collect::<BTreeSet<_>>().len();
        println!(
            "  {:<20} {:4} cards {:4} places",
            kind.key(),
            cards,
            list.len()
        );
    }
    for kind in Kind::ALL {
        let Some(list) = parsed_kinds.get(&kind) else {
            continue;
        };
        println!("\n-- parser: {} --", kind.title());
        for finding in list {
            println!(
                "  {:?} 《{}》 ability {} {}: {}",
                finding.card, finding.name, finding.ability, finding.path, finding.detail
            );
        }
    }

    // パーサーとスクリプトが意味では一致するが木構造を違えて書いている所は、`compare.rs` の正規化が隠している。
    // その各所はどちらかが採れる形：スクリプトを正とし、照合の都合に合わせた変更はしない。
    println!("\n-- the parse differs from the script only by the comparison's normalisation --");
    let mut only_normalisation: Vec<(&TargetCard, parse::Outcome)> = Vec::new();
    for card in &cards {
        let (check, failures, outcome) = check_one(card, &names);
        if !failures.is_empty() || check.verdict != Verdict::Exact {
            continue;
        }
        if outcome.card.abilities == card.def.abilities {
            continue;
        }
        only_normalisation.push((card, outcome));
    }
    println!("  cards: {}", only_normalisation.len());
    for (card, outcome) in &only_normalisation {
        println!(
            "  {:?} 《{}》 abilities script {} / parse {}",
            card.meta.def.id,
            card.meta.def.name,
            card.def.abilities.len(),
            outcome.card.abilities.len()
        );
        for (index, ability) in card.def.abilities.iter().enumerate() {
            let Some(other) = outcome.card.abilities.get(index) else {
                println!(
                    "    [{index}] script {:?}: no parsed ability",
                    ability.trigger
                );
                continue;
            };
            if ability == other {
                continue;
            }
            println!("    [{index}] {ability:?}");
            println!("         parse {other:?}");
        }
    }

    // 同じ言い回しを別の木構造で書いたもの：2枚のカードは1つの文面から書かれるので、せいぜい片方だけが最も素直な形。
    println!("\n-- the same wording written as different trees --");
    let mut groups: BTreeMap<String, Vec<&TargetCard>> = BTreeMap::new();
    for card in &cards {
        groups
            .entry(cardsim_raw::markup(&card.meta.text))
            .or_default()
            .push(card);
    }
    let repeated = groups.values().filter(|group| group.len() >= 2).count();
    let mut differing = 0;
    for group in groups.values().filter(|group| group.len() >= 2) {
        let signatures: BTreeSet<String> = group.iter().map(|card| signature(card)).collect();
        if signatures.len() < 2 {
            continue;
        }
        differing += 1;
        println!(
            "  group of {} cards, {} trees:",
            group.len(),
            signatures.len()
        );
        for card in group {
            println!(
                "    {:?} 《{}》 {}",
                card.meta.def.id,
                card.meta.def.name,
                shape_line(card)
            );
        }
    }
    println!("  groups of 2+ cards: {repeated} (with different trees: {differing})");

    // 1つの文面の段を複数の段に、または複数の段を1つに書いたもの：文面の文の数とスクリプトの最上位の段。
    // 1つの違いは普通で、ヘッダーの行や【進化時】／【超進化時】の分割による。2以上だけを並べる。
    println!("\n-- steps in the script vs sentences in the text --");
    let mut finer: Vec<String> = Vec::new();
    let mut coarser: Vec<String> = Vec::new();
    for card in &cards {
        let sentences = sentence_count(&cardsim_raw::markup(&card.meta.text));
        let steps: usize = card
            .def
            .abilities
            .iter()
            .map(|ability| top_steps(&ability.effect))
            .sum();
        let line = format!(
            "{:?} 《{}》 steps {steps} sentences {sentences}",
            card.meta.def.id, card.meta.def.name
        );
        if steps >= sentences + 2 {
            finer.push(line);
        } else if sentences >= steps + 2 {
            coarser.push(line);
        }
    }
    println!(
        "  the script has 2+ more steps than the text (finer): {}",
        finer.len()
    );
    for line in finer.iter().take(40) {
        println!("    {line}");
    }
    println!(
        "  the script has 2+ fewer steps than the text (coarser): {}",
        coarser.len()
    );
    for line in coarser.iter().take(40) {
        println!("    {line}");
    }
}

/// カードの文面の文：文面の行の「。」、ヘッダーの行（「【ファンファーレ】」だけ）は数えず、「。」の無い文面の行は1文として数える。
fn sentence_count(text: &str) -> usize {
    let markup = Markup::parse(text);
    let mut count = 0;
    for segment in &markup.segments {
        for line in &segment.lines {
            let line = line.text.trim();
            if line.is_empty() {
                continue;
            }
            let periods = line.matches('。').count();
            if periods > 0 {
                count += periods;
            } else if !line.starts_with('【') {
                count += 1;
            }
        }
    }
    count
}

/// 能力の効果が最上位で解決する段（`Seq` の要素、または効果自身）。
fn top_steps(effect: &cardsim_core::effect::Effect) -> usize {
    match effect {
        cardsim_core::effect::Effect::Seq(steps) => steps.len(),
        _ => 1,
    }
}

/// カードの能力を、トリガーと最上位の段の名前の1行にする。同じ言い回しのまとめ用で、カードの文面は無い。
fn shape_line(card: &TargetCard) -> String {
    card.def
        .abilities
        .iter()
        .map(|ability| {
            format!(
                "{:?}: [{}]",
                ability.trigger,
                step_names(&ability.effect).join(", ")
            )
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

/// カードの正規化した能力を文字列にする。同じ文面の2枚を比べるため。
fn signature(card: &TargetCard) -> String {
    card.def
        .abilities
        .iter()
        .map(|ability| format!("{:?}", compare::normalize_ability(ability.clone())))
        .collect::<Vec<_>>()
        .join(" ; ")
}
#[cfg(test)]
mod tests {
    use super::*;
    use cardsim_core::effect::Target;

    fn id() -> CardId {
        CardId::new(5550003)
    }

    fn scan_effect(effect: Effect) -> Vec<Finding> {
        scan(
            id(),
            "試験用",
            &[Ability::new(cardsim_core::Trigger::Spell, effect)],
        )
    }

    fn heal(value: i32) -> Effect {
        Effect::Heal(Target::OwnLeader, Value::Const(value))
    }

    #[test]
    fn a_nested_if_is_found() {
        let findings = scan_effect(Effect::If(
            Cond::Overflow,
            Box::new(Effect::If(Cond::OwnTurn, Box::new(heal(2)))),
        ));
        assert!(findings.iter().any(|f| f.kind == Kind::NestedIf));
    }

    #[test]
    fn two_neighbouring_ifs_with_one_condition_are_found() {
        let findings = scan_effect(Effect::Seq(vec![
            Effect::If(Cond::Overflow, Box::new(heal(2))),
            Effect::If(Cond::Overflow, Box::new(Effect::Draw(1.into()))),
        ]));
        assert!(findings.iter().any(|f| f.kind == Kind::SameConditionPair));
    }

    #[test]
    fn one_condition_read_again_inside_its_own_body_is_found() {
        let findings = scan_effect(Effect::If(
            Cond::Overflow,
            Box::new(Effect::Seq(vec![
                heal(2),
                Effect::If(Cond::Overflow, Box::new(Effect::Draw(1.into()))),
            ])),
        ));
        assert!(findings.iter().any(|f| f.kind == Kind::ConditionRechecked));
    }

    #[test]
    fn the_same_step_twice_and_a_repeat_of_one_card_are_found() {
        let findings = scan_effect(Effect::Seq(vec![
            Effect::Damage(Target::EnemyLeader, Value::Const(1)),
            Effect::Damage(Target::EnemyLeader, Value::Const(1)),
            Effect::RepeatX(
                Value::Combo,
                Box::new(Effect::Summon(CardId::new(5550004), 1.into())),
            ),
        ]));
        assert!(findings.iter().any(|f| f.kind == Kind::DuplicatedSteps));
        assert!(findings.iter().any(|f| f.kind == Kind::RepeatedSingleton));
    }

    #[test]
    fn degenerate_shapes_are_found() {
        let findings = scan_effect(Effect::Seq(vec![
            heal(1),
            Effect::Repeat(1, Box::new(Effect::Draw(2.into()))),
            Effect::RepeatX(
                Value::Const(3),
                Box::new(Effect::Damage(Target::EnemyLeader, Value::Const(1))),
            ),
            Effect::If(
                Cond::Not(Box::new(Cond::Not(Box::new(Cond::Overflow)))),
                Box::new(heal(3)),
            ),
        ]));
        let kinds: Vec<Kind> = findings.iter().map(|f| f.kind).collect();
        assert!(kinds.contains(&Kind::RepeatOne));
        assert!(kinds.contains(&Kind::ConstantRepeatX));
        assert!(kinds.contains(&Kind::DoubleNot));
    }

    #[test]
    fn a_wrapper_around_a_single_step_is_found() {
        let findings = scan_effect(Effect::Repeat(
            2,
            Box::new(Effect::Seq(vec![Effect::Draw(1.into())])),
        ));
        assert!(findings.iter().any(|f| f.kind == Kind::WrapperOnly));
    }
}
