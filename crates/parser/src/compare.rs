//! パースしたカードとスクリプトの定義（正解）の比較。
//! 照合ツールが行ってよい正規化も含む。
//! 正規化が吸収してよいのは、文面とスクリプトの両方で同じ意味になると説明できる差だけ。
//! 一致率を上げるために意味の変わる正規化を足さない。

use cardsim_core::effect::FaithDef;
use cardsim_core::effect::Target as EffectTarget;
use cardsim_core::{Ability, CardId, Cond, Effect, Keywords, OptionReveal, Rewrite};

/// 照合用に効果を正規化する。単一要素の `Seq` と1回の繰り返しを内部の効果に置き換える。
/// 入れ子の `Seq` は統合しない。パーサー側の平坦化は `morph.rs` が担当する。
pub(crate) fn normalize_effect(effect: Effect) -> Effect {
    match effect {
        Effect::Seq(steps) => {
            let mut steps: Vec<Effect> = steps.into_iter().map(normalize_effect).collect();
            canonical_play_mode_order(&mut steps);
            match steps.len() {
                1 => steps.into_iter().next().expect("one step"),
                _ => Effect::Seq(steps),
            }
        }
        Effect::If(cond, inner) => {
            canonical_condition_nest(Effect::If(cond, Box::new(normalize_effect(*inner))))
        }
        Effect::IfElse(cond, then, otherwise) => Effect::IfElse(
            cond,
            Box::new(normalize_effect(*then)),
            Box::new(normalize_effect(*otherwise)),
        ),
        Effect::Afterwards(inner) => Effect::Afterwards(Box::new(normalize_effect(*inner))),
        Effect::OncePerTurn(inner) => Effect::OncePerTurn(Box::new(normalize_effect(*inner))),
        // 1回の繰り返しは内部の効果と同じ。
        Effect::Repeat(1, inner) => normalize_effect(*inner),
        Effect::Repeat(n, inner) => Effect::Repeat(n, Box::new(normalize_effect(*inner))),
        Effect::RepeatX(cardsim_core::Value::Const(1), inner) => normalize_effect(*inner),
        Effect::RepeatX(v, inner) => Effect::RepeatX(v, Box::new(normalize_effect(*inner))),
        Effect::Modes(steps) => Effect::Modes(steps.into_iter().map(normalize_effect).collect()),
        Effect::InTurn(steps) => Effect::InTurn(steps.into_iter().map(normalize_effect).collect()),
        Effect::NextUnusedOption(steps) => {
            Effect::NextUnusedOption(steps.into_iter().map(normalize_effect).collect())
        }
        // 選択肢の結果の見え方は効果文から読めず、カードごとに実機で決まる [rule:visible.random-option] [rule:visible.random-option-hidden]。
        // 照合では `Both` と `Owner` を同じに扱う。
        Effect::RandomOptions(_, n, steps) => Effect::RandomOptions(
            OptionReveal::Owner,
            n,
            steps.into_iter().map(normalize_effect).collect(),
        ),
        Effect::RandomUnusedOption(steps) => {
            Effect::RandomUnusedOption(steps.into_iter().map(normalize_effect).collect())
        }
        Effect::PayFaith { cost, then } => Effect::PayFaith {
            cost,
            then: Box::new(normalize_effect(*then)),
        },
        Effect::Necromancy { cost, then } => Effect::Necromancy {
            cost,
            then: Box::new(normalize_effect(*then)),
        },
        Effect::EarthRite { cost, then } => Effect::EarthRite {
            cost,
            then: Box::new(normalize_effect(*then)),
        },
        Effect::PayPp { cost, then } => Effect::PayPp {
            cost,
            then: Box::new(normalize_effect(*then)),
        },
        Effect::DiscardRandomHandMatching { filter, then } => Effect::DiscardRandomHandMatching {
            filter,
            then: Box::new(normalize_effect(*then)),
        },
        Effect::ConsumeSigil { kind, count, then } => Effect::ConsumeSigil {
            kind,
            count,
            then: then.map(|inner| Box::new(normalize_effect(*inner))),
        },
        other => other,
    }
}

/// `If(a, If(b, x))` の入れ子の順を揃える。条件の判定は状態を変えないので、間に段を挟まない入れ子の順は結果を変えない。
/// `else` のある形と、間に段がある形は入れ子でないので触らない。
fn canonical_condition_nest(effect: Effect) -> Effect {
    let mut conds = Vec::new();
    let mut body = effect;
    while let Effect::If(cond, inner) = body {
        conds.push(cond);
        body = *inner;
    }
    conds.sort_by_key(|cond| format!("{cond:?}"));
    for cond in conds.into_iter().rev() {
        body = Effect::If(cond, Box::new(body));
    }
    body
}

/// 選択数が `If(cond, 0, n)` で、条件を満たすと選択対象がなくなる枠を列挙する。
fn emptied_choices(choices: &[cardsim_core::ChoiceSpec]) -> Vec<(usize, Cond)> {
    let mut emptied = Vec::new();
    for (slot, choice) in choices.iter().enumerate() {
        if let cardsim_core::Value::If(cond, taken, otherwise) = &choice.count
            && matches!(**taken, cardsim_core::Value::Const(0))
            && !matches!(**otherwise, cardsim_core::Value::Const(0))
        {
            emptied.push((slot, (**cond).clone()));
        }
    }
    emptied
}

/// 条件に応じて選択対象か全体へ働く効果を、照合用の順序へ揃える。
/// 選択数が0になる場合の冗長な条件を外し、全体へ働く条件付きの段を先に置く。
fn normalize_choice_guard(effect: Effect, choices: &[cardsim_core::ChoiceSpec]) -> Effect {
    let emptied = emptied_choices(choices);
    if emptied.is_empty() {
        return effect;
    }
    let Effect::Seq(steps) = effect else {
        return effect;
    };
    let mut steps: Vec<Effect> = steps
        .into_iter()
        .map(|step| match step {
            Effect::If(Cond::Not(inner), body)
                if emptied.iter().any(|(slot, cond)| {
                    *cond == *inner && effect_only_uses_choice(&body, *slot)
                }) =>
            {
                *body
            }
            other => other,
        })
        .collect();
    // 条件が真なら選択対象は空になるため、全体へ働く条件付きの段を先に置く。
    // 移してよいのは、移す前後で条件の答えが変わらないときだけ（越える段は選択にしか働かないので、選択したカードの存在・体力・持ち主と、リーダーの体力・手札だけを変える）。
    for i in (0..steps.len().saturating_sub(1)).rev() {
        let guarded = match &steps[i + 1] {
            Effect::If(cond, _) => emptied.iter().any(|(slot, c)| {
                c == cond
                    && effect_only_uses_choice(&steps[i], *slot)
                    && !cond_reads_chosen_facts(c)
            }),
            _ => false,
        };
        if guarded {
            steps.swap(i, i + 1);
        }
    }
    match steps.len() {
        1 => steps.into_iter().next().expect("one step"),
        _ => Effect::Seq(steps),
    }
}

/// 隣り合う相補的な条件付きの段を、否定条件の段が先になるように並べる。
/// 対象は起動中に値が変わらないエンハンスと超進化の条件。
fn canonical_play_mode_order(steps: &mut [Effect]) {
    for index in 0..steps.len().saturating_sub(1) {
        if complementary_play_mode(&steps[index], &steps[index + 1]) {
            steps.swap(index, index + 1);
        }
    }
}

/// 相補的なエンハンス・超進化条件が並び、右側が否定条件なら `true`。
fn complementary_play_mode(left: &Effect, right: &Effect) -> bool {
    match (left, right) {
        (Effect::If(cond, _), Effect::If(Cond::Not(other), _)) => {
            **other == *cond && fixed_mode(cond)
        }
        _ => false,
    }
}

fn fixed_mode(cond: &Cond) -> bool {
    matches!(cond, Cond::Enhanced(_) | Cond::SuperEvolving)
}

/// 選んだカードにだけ働く段が変えうる事実を、`c` が読むか。
///
/// 選択の枚数が `If(c, 0, n)` なら、`c` が成り立つとき選ぶカードは0枚で、選んだカードにだけ働く段は何もしない。
/// なので `If(c, …)` の段をその段の前へ移しても、`c` の答えが同じなら結果は変わらない。
/// 移すと `c` を判定する時点がその段より前になるので、その段が変えうる事実を `c` が読むなら移さない。`Cond` のすべてのケースを並べる。
/// 新しい条件はどちらの側かを書くまでコンパイルしない。
fn cond_reads_chosen_facts(cond: &Cond) -> bool {
    match cond {
        // 能力の主（これ）の今の体力・攻撃力・進化。
        Cond::ThisLifeAtMost(_)
        | Cond::ThisAtkLessThanLife
        | Cond::ThisAtkGreaterThanLife
        | Cond::ThisEvolved
        | Cond::ThisSuperEvolved => true,
        // 場のカードの存在・並び・体力・攻撃力・キーワード・進化。
        Cond::OwnBoardAtLeast(_)
        | Cond::OwnAmuletsAtLeast(_)
        | Cond::OwnCardOriginalCostAtLeast(_)
        | Cond::OwnCardsOfOriginalCostAtLeast { .. }
        | Cond::OwnFollowerOriginalCostAtLeast(_)
        | Cond::OwnSuperEvolvedFollower
        | Cond::OwnEvolvedFollower
        | Cond::OwnLastWordsCard
        | Cond::OwnNamedOnBoard(_)
        | Cond::OtherCardOfOriginalCostOnBoard(_)
        | Cond::EngagedDamaged
        | Cond::ChoseAlly(..) => true,
        // 手札。
        Cond::HandSpellsAtLeast(_)
        | Cond::HandCountAtLeast(_)
        | Cond::HandSameCostAtLeast(_)
        | Cond::HandTopOriginalCostsExceed(_) => true,
        // この解決で捨てたカードの種類。選択したカードを捨てる段が変える。
        Cond::DiscardedKind(_) => true,
        // リーダーの体力。
        Cond::OwnLeaderLifeAtMost(_) | Cond::OwnLifeAboveEnemy => true,
        // 対象の手札のカードのコストと、対象のユニット（`Target::Entering`）の状態。
        Cond::SubjectCostIn(_) | Cond::SubjectHasKeyword(_) | Cond::SubjectSuperEvolved => true,
        Cond::Not(inner) => cond_reads_chosen_facts(inner),
        // 手番・プレイ時の条件・履歴・デッキ・PP・コンボ・ゲージ・連携・主語の印刷された性質は、選択にしか働かない段が変えない。
        Cond::Enhanced(_)
        | Cond::Overflow
        | Cond::SuperEvolving
        | Cond::MaxPpAtLeast(_)
        | Cond::SuperEvolveTurn
        | Cond::ThisCostIs(_)
        | Cond::AttackingFollower
        | Cond::SubjectOriginalCostIs(_)
        | Cond::AttackedLeaderLastTurn
        | Cond::RallyAtLeast(_)
        | Cond::OwnTurn
        | Cond::GaugeAtLeast(_)
        | Cond::ComboAtLeast(_)
        | Cond::ArtifactKindsAtLeast(_)
        | Cond::FusedCostAtLeast(_)
        | Cond::FusedKindsAtLeast(_)
        | Cond::DeckHighlander
        | Cond::Chose(_)
        | Cond::SubjectNamed(_)
        | Cond::SubjectClass(_)
        | Cond::SpellboostsAtLeast(_)
        | Cond::EnteredThisBattleNamedAtLeast(..)
        | Cond::BothMaxPpAtLeast(_)
        | Cond::NoAllyFollowerAttackedThisTurn
        | Cond::ActedAmuletThisTurn(_)
        | Cond::BattleEvolvesAtLeast(_)
        | Cond::PlayedOriginalCostsInclude(_)
        | Cond::DeckHighlanderAtPlay => false,
    }
}

/// `inner` が `outer` を含意するか。高いゲージやエンハンスの閾値を満たすと、低い閾値も満たす。`morph.rs` の規則Dと構造の調査が使う。
pub(crate) fn implies(outer: &Cond, inner: &Cond) -> bool {
    match (outer, inner) {
        (Cond::GaugeAtLeast(lower), Cond::GaugeAtLeast(higher)) => higher >= lower,
        (Cond::Enhanced(lower), Cond::Enhanced(higher)) => higher >= lower,
        _ => false,
    }
}

pub(crate) fn normalize_ability(ability: Ability) -> Ability {
    let choices = ability.choices;
    let effect = normalize_effect(ability.effect);
    let effect = normalize_choice_guard(effect, &choices);
    // 効果全体と対象の選択の両方に掛かる条件（`If(c, E)` と `count: If(c, n, 0)`）は、選択数の条件だけと同じ処理を表す。
    // 条件が偽なら選択にカードが無く、`E` は何にも働かない。
    // スクリプトは両方の書き方を使う（同時に使うこともある）ので、外側の `If` を外し、どちらの書き方にもある選択数の条件を残す。
    let drop_guard = match (&effect, choices.len()) {
        (Effect::If(cond, inner), 1) => {
            let count_guarded = match &choices[0].count {
                cardsim_core::Value::If(count_cond, _, otherwise) => {
                    count_cond.as_ref() == cond
                        && matches!(**otherwise, cardsim_core::Value::Const(0))
                }
                _ => false,
            };
            count_guarded && effect_only_uses_choice(inner, 0)
        }
        _ => false,
    };
    if drop_guard {
        let Effect::If(_, inner) = effect else {
            unreachable!("drop_guard checked an If")
        };
        return Ability {
            trigger: ability.trigger,
            choices,
            effect: *inner,
            home: ability.home,
        };
    }
    Ability {
        trigger: ability.trigger,
        choices,
        effect,
        home: ability.home,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    /// 比較対象の欄がすべてスクリプトと等しい。
    Exact,
    /// 誤った値は無いが、一部が未対応（少なくとも1つの能力はスクリプトと等しい）。
    Partial,
    /// 何も作れなかった。
    Unsupported,
    /// パーサーがスクリプトと違う値を作った。
    Wrong,
}

#[derive(Clone, Copy, Debug)]
pub struct Fields {
    pub abilities: bool,
    pub enhance: bool,
    pub keywords: bool,
    pub countdown: bool,
    pub rewrites: bool,
    pub has_spellboost: bool,
    pub faith: bool,
    /// データの【信仰】の紐づけと、スクリプトの信仰を使う効果が対応するか。
    pub faith_link: bool,
}

impl Fields {
    pub const NAMES: [&'static str; 8] = [
        "abilities",
        "enhance",
        "keywords",
        "countdown",
        "rewrites",
        "has_spellboost",
        "faith",
        "faith_link",
    ];

    /// 印刷された性質の欄がすべて一致するか（能力の文を読めたかによらない）。
    pub fn properties_agree(&self) -> bool {
        self.keywords
            && self.countdown
            && self.rewrites
            && self.has_spellboost
            && self.faith
            && self.faith_link
    }

    pub fn as_array(&self) -> [bool; 8] {
        [
            self.abilities,
            self.enhance,
            self.keywords,
            self.countdown,
            self.rewrites,
            self.has_spellboost,
            self.faith,
            self.faith_link,
        ]
    }

    pub fn all(&self) -> bool {
        self.as_array().iter().all(|b| *b)
    }
}

#[derive(Clone, Debug)]
pub struct Check {
    pub verdict: Verdict,
    pub fields: Fields,
    /// 照合に使ったスクリプト側の【信仰】。別のカードの信仰に紐づくカードは、そのカードのもの。
    pub faith: Option<FaithDef>,
    /// 照合に使ったパーサー側の【信仰】。
    pub parsed_faith: Option<FaithDef>,
    /// データに【信仰】の文面があるのに、パーサーが読めなかった。
    pub faith_text_unread: bool,
    /// 能力ごとのトリガー名と、パース結果がスクリプトに一致するか。
    pub ability_matches: Vec<(String, bool)>,
    /// 能力や性質に見つかった差の短い分類名。
    pub wrong: Vec<String>,
    /// 能力の数（スクリプト側とパーサー側）。
    pub counts: AbilityCounts,
}

/// 照合前後の能力数。
/// 同じトリガーをまとめると構造が一致しても、元の能力数が異なる場合があるため別に比較する。
/// 文面を完全に読めた場合の数の違いは不一致、未読部分がある場合は未対応として扱う。
#[derive(Clone, Copy, Debug, Default)]
pub struct AbilityCounts {
    /// 統合前のスクリプトの能力数。
    pub script: usize,
    /// 統合前のパース結果の能力数。
    pub parsed: usize,
    /// 統合後のスクリプトの能力数。比較には統合後の並びを使う。
    pub merged_script: usize,
    pub merged_parsed: usize,
}

impl AbilityCounts {
    /// 統合前の能力数がスクリプトとパース結果で異なるか。
    pub fn differ(&self) -> bool {
        self.script != self.parsed
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Target<'a> {
    pub id: CardId,
    pub abilities: &'a [Ability],
    pub enhance: &'a [u8],
    pub keywords: Keywords,
    pub countdown: Option<u8>,
    pub rewrites: &'a [Rewrite],
    pub has_spellboost: bool,
    pub faith: Option<FaithDef>,
    /// データの【信仰】の紐づけ（`CardDef::faith_link`）。信仰を持つカードは自身を指す。
    pub faith_link: Option<CardId>,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Parsed<'a> {
    pub abilities: &'a [Ability],
    pub enhance: &'a [u8],
    pub keywords: Keywords,
    pub countdown: Option<u8>,
    pub rewrites: &'a [Rewrite],
    pub has_spellboost: bool,
    pub faith: Option<FaithDef>,
    /// データに【信仰】の文面があるのに、パーサーが読めなかった。
    pub faith_text_unread: bool,
    /// パーサーが未対応の部分を1つ以上報告した。
    pub incomplete: bool,
}

/// 照合用に、隣接する同じトリガーの能力をまとめる。後の能力に選択枠がある場合はまとめない。
/// 【進化時】に続く【超進化時】は条件付きの効果として追加する [rule:evolve.on-evolve-triggers]。
/// ゲームの能力定義を書き換える処理には使わない。
fn merge_same_trigger(abilities: Vec<Ability>) -> Vec<Ability> {
    let mut merged: Vec<Ability> = Vec::new();
    for mut ability in abilities {
        let mergeable = merged.last().is_some_and(|last| {
            ability.choices.is_empty()
                && (last.trigger == ability.trigger
                    || (last.trigger == cardsim_core::Trigger::Evolve
                        && ability.trigger == cardsim_core::Trigger::SuperEvolve))
        });
        if !mergeable {
            merged.push(ability);
            continue;
        }
        let last = merged
            .last_mut()
            .expect("mergeable implies a previous ability");
        let taken = std::mem::replace(&mut ability.effect, Effect::Seq(Vec::new()));
        let effect = if last.trigger == ability.trigger {
            taken
        } else {
            Effect::If(Cond::SuperEvolving, Box::new(taken))
        };
        let so_far = std::mem::replace(&mut last.effect, Effect::Seq(Vec::new()));
        last.effect = match so_far {
            Effect::Seq(mut steps) => {
                steps.push(effect);
                Effect::Seq(steps)
            }
            other => Effect::Seq(vec![other, effect]),
        };
    }
    merged
}

/// 同じトリガーの能力を統合し、照合用の正規化を施したスクリプトの能力の並び。
pub(crate) fn normalize_script(abilities: &[Ability]) -> Vec<Ability> {
    merge_same_trigger(abilities.to_vec())
        .into_iter()
        .map(normalize_ability)
        .collect()
}

/// パース結果の能力を照合用に正規化する。
/// スクリプトと共通の正規化に加え、`morph.rs` のパーサー専用の変換を適用する。
/// 能力の統合で新たな入れ子や隣接する条件が生じるため、パース時に変換済みでも再適用する。
pub(crate) fn normalize_parsed(abilities: &[Ability]) -> Vec<Ability> {
    merge_same_trigger(abilities.to_vec())
        .into_iter()
        .map(|mut ability| {
            ability.effect = crate::morph::best_shape_after_merge(ability.effect);
            normalize_ability(ability)
        })
        .collect()
}

/// データの【信仰】の紐づけと、スクリプトの信仰を使う効果が食い違わないか[rule:faith.linked]。
/// 信仰を持たないカードと、別のカードの信仰に紐づくカードは、スクリプトが信仰を読む・払う・能力を持たせるときだけ紐づく。
/// 自分の信仰を持つカードは、信仰そのものを印刷された性質として持つので、使う効果を必要としない。
fn faith_link_agrees(target: &Target<'_>) -> bool {
    let uses_faith = uses_faith(target.abilities);
    match target.faith_link {
        Some(owner) if owner != target.id => uses_faith,
        None => !uses_faith,
        Some(_) => true,
    }
}

/// スクリプトに信仰を読む・払う・能力を持たせる効果があるか。
pub(crate) fn uses_faith(abilities: &[Ability]) -> bool {
    abilities
        .iter()
        .any(|ability| effect_uses_faith(&ability.effect))
}

/// 信仰を読む・払う・能力を持たせる効果。信仰値を読む `Value::FaithSplit` は `Effect::SplitFaith` が決めた値だけを読むので、分割の段を目印にする。
fn effect_uses_faith(effect: &Effect) -> bool {
    match effect {
        Effect::PayFaith { .. } | Effect::GrantFaith(_) | Effect::SplitFaith => true,
        Effect::Grant(cardsim_core::effect::Target::LinkedFaith, _) => true,
        Effect::Seq(steps)
        | Effect::Modes(steps)
        | Effect::InTurn(steps)
        | Effect::NextUnusedOption(steps)
        | Effect::RandomOptions(_, _, steps)
        | Effect::RandomUnusedOption(steps) => steps.iter().any(effect_uses_faith),
        Effect::If(_, inner)
        | Effect::Afterwards(inner)
        | Effect::OncePerTurn(inner)
        | Effect::Repeat(_, inner)
        | Effect::RepeatX(_, inner) => effect_uses_faith(inner),
        Effect::IfElse(_, then, otherwise) => {
            effect_uses_faith(then) || effect_uses_faith(otherwise)
        }
        Effect::Necromancy { then, .. }
        | Effect::EarthRite { then, .. }
        | Effect::PayPp { then, .. }
        | Effect::DiscardRandomHandMatching { then, .. } => effect_uses_faith(then),
        Effect::ConsumeSigil { then, .. } => then.as_deref().is_some_and(effect_uses_faith),
        _ => false,
    }
}

pub(crate) fn compare(target: Target<'_>, parsed: Parsed<'_>) -> Check {
    let target_abilities = normalize_script(target.abilities);
    let parsed_abilities = normalize_parsed(parsed.abilities);
    let abilities_equal = target_abilities == parsed_abilities;
    let counts = AbilityCounts {
        script: target.abilities.len(),
        parsed: parsed.abilities.len(),
        merged_script: target_abilities.len(),
        merged_parsed: parsed_abilities.len(),
    };

    let fields = Fields {
        abilities: abilities_equal,
        enhance: target.enhance == parsed.enhance,
        keywords: target.keywords == parsed.keywords,
        countdown: target.countdown == parsed.countdown,
        rewrites: target.rewrites == parsed.rewrites,
        has_spellboost: target.has_spellboost == parsed.has_spellboost,
        // 文面が読めない【信仰】は、スクリプトが信仰を書き忘れていても違いにする。
        faith: target.faith == parsed.faith && !parsed.faith_text_unread,
        faith_link: faith_link_agrees(&target),
    };

    let mut ability_matches = Vec::new();
    let mut wrong = Vec::new();
    // 文面を完全に読めた場合は、統合後の構造が一致しても能力数の違いを報告する。
    // 未読部分があれば能力を生成できない場合があるため、未対応として別に集計する。
    if counts.differ() && !parsed.incomplete {
        wrong.push(format!(
            "count:abilities {}→{}",
            counts.script, counts.parsed
        ));
    }
    if parsed_abilities.len() == target_abilities.len() {
        for (i, (t, p)) in target_abilities.iter().zip(&parsed_abilities).enumerate() {
            let equal = t == p;
            ability_matches.push((format!("{:?}", t.trigger), equal));
            if !equal {
                wrong.push(format!("ability{i}:{}", short_difference(t, p)));
            }
        }
    } else {
        // 能力数が違う場合は、トリガーが揃う範囲で先頭から比較する。
        let mut aligned = true;
        for (t, p) in target_abilities.iter().zip(&parsed_abilities) {
            if t.trigger != p.trigger {
                aligned = false;
                break;
            }
            let equal = t == p;
            ability_matches.push((format!("{:?}", t.trigger), equal));
            if !equal {
                wrong.push(format!("ability:{}", short_difference(t, p)));
            }
        }
        if !aligned {
            ability_matches.clear();
            wrong.retain(|w| !w.starts_with("ability"));
        }
    }
    for (name, equal) in [
        ("enhance", fields.enhance),
        ("keywords", fields.keywords),
        ("countdown", fields.countdown),
        ("rewrites", fields.rewrites),
        ("has_spellboost", fields.has_spellboost),
        ("faith", fields.faith),
        ("faith_link", fields.faith_link),
    ] {
        if !equal {
            wrong.push(format!("field:{name}"));
        }
    }

    // 能力の数の違いは、比較対象の欄が等しくてもカードを `wrong` にする（統合した木構造は等しくても、スクリプトにはパーサーが作らなかった能力がありうる）。
    // そのため欄より先に違いを見る。
    let verdict = if !wrong.is_empty() {
        Verdict::Wrong
    } else if fields.all() {
        Verdict::Exact
    } else if parsed.incomplete {
        if ability_matches.iter().any(|(_, equal)| *equal) {
            Verdict::Partial
        } else {
            Verdict::Unsupported
        }
    } else {
        // 文面を完全に読めたのに能力の並びが一致しない場合も、不一致として数える。
        Verdict::Wrong
    };
    Check {
        verdict,
        fields,
        faith: target.faith,
        parsed_faith: parsed.faith,
        faith_text_unread: parsed.faith_text_unread,
        ability_matches,
        wrong,
        counts,
    }
}

/// 2つの能力がどう違うかの短い区分（カードの文面は持たない）。
fn short_difference(target: &Ability, parsed: &Ability) -> String {
    if target.trigger != parsed.trigger {
        return "trigger".into();
    }
    if target.choices.len() != parsed.choices.len()
        || target
            .choices
            .iter()
            .zip(&parsed.choices)
            .any(|(a, b)| a != b)
    {
        return "choices".into();
    }
    let name = |e: &Effect| {
        let d = format!("{e:?}");
        d.split(['(', ' ', '{']).next().unwrap_or(&d).to_string()
    };
    format!("effect:{}→{}", name(&target.effect), name(&parsed.effect))
}

/// 効果が選択枠 `slot` に働くだけのとき真。
pub(crate) fn effect_only_uses_choice(effect: &Effect, slot: usize) -> bool {
    let only = |target: &EffectTarget| matches!(target, EffectTarget::Chosen(s) if *s == slot);
    match effect {
        Effect::Damage(t, _) | Effect::Destroy(t) | Effect::Banish(t) | Effect::ReturnToHand(t) => {
            only(t)
        }
        Effect::Buff(t, _, _) | Effect::Heal(t, _) | Effect::HealToFull(t) => only(t),
        Effect::BuffX(t, _, _) | Effect::Grant(t, _) | Effect::Lose(t, _) => only(t),
        Effect::ModifyCost(t, _) | Effect::SetCost(t, _) => only(t),
        Effect::Discard(s) => *s == slot,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cardsim_core::Value;
    use cardsim_core::effect::{ChoiceFilter, ChoiceSpec, Event};
    use cardsim_core::{Actor, EvolutionKind, EvolutionMethod, Watch, Zone};

    /// 選んだ1枚を消滅させ、【エンハンス_5】で「すべて」に置き換える文について、見出しの行を独自の能力として書く形（(card:10062110)・(card:10862310) のスクリプト）。
    fn two_abilities_with_the_line_apart() -> Vec<Ability> {
        let cond = || Cond::Enhanced(5);
        vec![
            Ability {
                trigger: cardsim_core::Trigger::Spell,
                choices: vec![ChoiceSpec {
                    filter: ChoiceFilter::EnemyFollowerLifeAtMost(3),
                    count: Value::when(cond(), 0, 1),
                }],
                effect: Effect::If(
                    Cond::Not(Box::new(cond())),
                    Box::new(Effect::Banish(EffectTarget::Chosen(0))),
                ),
                home: cardsim_core::AbilityHome::Card,
            },
            Ability::new(
                cardsim_core::Trigger::Spell,
                Effect::If(
                    cond(),
                    Box::new(Effect::Banish(EffectTarget::EnemyFollowersLifeAtMost(3))),
                ),
            ),
        ]
    }

    /// 同じ文面を1つの能力にまとめて書く形。統合すると木構造は上の形と等しく、能力の数だけが1と2で違う。
    fn one_ability_that_merges_the_line() -> Vec<Ability> {
        vec![Ability {
            trigger: cardsim_core::Trigger::Spell,
            choices: vec![ChoiceSpec {
                filter: ChoiceFilter::EnemyFollowerLifeAtMost(3),
                count: Value::when(Cond::Enhanced(5), 0, 1),
            }],
            effect: Effect::Seq(vec![
                Effect::Banish(EffectTarget::Chosen(0)),
                Effect::If(
                    Cond::Enhanced(5),
                    Box::new(Effect::Banish(EffectTarget::EnemyFollowersLifeAtMost(3))),
                ),
            ]),
            home: cardsim_core::AbilityHome::Card,
        }]
    }

    fn check(script: &[Ability], parsed: &[Ability], incomplete: bool) -> Check {
        compare(
            Target {
                id: CardId::new(7_000_000),
                abilities: script,
                enhance: &[],
                keywords: Keywords::NONE,
                countdown: None,
                rewrites: &[],
                has_spellboost: false,
                faith: None,
                faith_link: None,
            },
            Parsed {
                abilities: parsed,
                enhance: &[],
                keywords: Keywords::NONE,
                countdown: None,
                rewrites: &[],
                has_spellboost: false,
                faith: None,
                faith_text_unread: false,
                incomplete,
            },
        )
    }

    #[test]
    fn a_count_difference_is_a_difference_even_when_the_trees_are_equal() {
        let script = two_abilities_with_the_line_apart();
        let parsed = one_ability_that_merges_the_line();
        let result = check(&script, &parsed, false);
        // 比較対象の欄は一致する（統合で木構造が等しくなる）…
        assert!(result.fields.all(), "{:?}", result.fields);
        // …が、スクリプトにはパーサーが作らなかった能力がある。
        assert_eq!(result.counts.script, 2);
        assert_eq!(result.counts.parsed, 1);
        assert!(result.counts.differ());
        assert_eq!(result.counts.merged_script, 1);
        assert_eq!(result.counts.merged_parsed, 1);
        assert_eq!(result.verdict, Verdict::Wrong);
        assert_eq!(result.wrong, ["count:abilities 2→1"]);
    }

    #[test]
    fn a_count_difference_with_an_unread_part_is_not_a_difference() {
        // パーサーが読めなかった区切りは能力を作らない。数が少ないのは想定内で、カードは `unsupported`／`partial` のまま。
        let result = check(&[], &one_ability_that_merges_the_line(), true);
        assert_eq!(result.verdict, Verdict::Unsupported);
        assert!(result.wrong.is_empty(), "{:?}", result.wrong);
        assert!(result.counts.differ());
    }

    /// 1回の回復。能力の木構造を組むだけのテスト用。
    fn heal(value: i32) -> Effect {
        Effect::Heal(EffectTarget::OwnLeader, Value::Const(value))
    }

    #[test]
    fn the_parser_only_flattening_is_not_applied_to_the_scripts() {
        // 入れ子の `Seq` を平らにするのはパーサーの出力にだけ掛ける補正で、平らでないスクリプトは違いとして残る。
        let nested = Effect::Seq(vec![heal(1), Effect::Seq(vec![heal(2), heal(3)])]);
        let flat = Effect::Seq(vec![heal(1), heal(2), heal(3)]);
        let parsed = [Ability::new(cardsim_core::Trigger::Spell, flat.clone())];
        let script = [Ability::new(cardsim_core::Trigger::Spell, nested)];
        assert!(!check(&script, &parsed, false).fields.abilities);
        // 同じ平らな木構造どうしは一致する（比較そのものは壊れていない）。
        let script = [Ability::new(cardsim_core::Trigger::Spell, flat)];
        assert!(check(&script, &parsed, false).fields.abilities);
    }

    #[test]
    fn a_following_ability_with_a_choice_is_not_merged() {
        // 同じトリガーの能力をまとめてよいのは、後の能力が選択を持たないときだけ。
        // 選択ごとまとめると選択の違いが消え、違う木構造が一致に見える。
        let ability = |filter| Ability {
            trigger: cardsim_core::Trigger::Fanfare,
            choices: vec![ChoiceSpec {
                filter,
                count: Value::Const(1),
            }],
            effect: Effect::Banish(EffectTarget::Chosen(0)),
            home: cardsim_core::AbilityHome::Card,
        };
        let first = Ability::new(cardsim_core::Trigger::Fanfare, heal(1));
        let script = [
            first.clone(),
            ability(ChoiceFilter::EnemyFollowerLifeAtMost(3)),
        ];
        let parsed = [first, ability(ChoiceFilter::EnemyFollowerLifeAtMost(4))];
        let result = check(&script, &parsed, false);
        assert_eq!(result.counts.script, 2);
        assert_eq!(result.counts.parsed, 2);
        assert!(!result.fields.abilities, "{:?}", result.fields);
        assert_eq!(result.verdict, Verdict::Wrong);
    }

    #[test]
    fn a_super_evolve_ability_after_an_evolve_ability_is_folded_into_it() {
        // 【進化時】の直後の【超進化時】は、超進化のときにだけ働く条件付きの効果として前の能力に畳む [rule:evolve.on-evolve-triggers]。
        let evolve = Ability::new(cardsim_core::Trigger::Evolve, heal(1));
        let super_evolve = Ability::new(cardsim_core::Trigger::SuperEvolve, heal(2));
        assert_eq!(
            normalize_script(&[evolve, super_evolve]),
            vec![Ability::new(
                cardsim_core::Trigger::Evolve,
                Effect::Seq(vec![
                    heal(1),
                    Effect::If(Cond::SuperEvolving, Box::new(heal(2))),
                ])
            )]
        );
    }

    /// 信仰値を読むスクリプト（(card:90034330) の形）。
    fn faith_reading_ability() -> Ability {
        Ability::new(
            cardsim_core::Trigger::Spell,
            Effect::Seq(vec![
                Effect::SplitFaith,
                Effect::Heal(EffectTarget::OwnLeader, Value::FaithSplit(0)),
            ]),
        )
    }

    /// 同じ能力をスクリプトとパース結果の両方に置き、データの紐づけだけを変えて比べる。
    fn check_abilities(faith_link: Option<CardId>, abilities: &[Ability]) -> Check {
        let id = CardId::new(7_000_001);
        compare(
            Target {
                id,
                abilities,
                enhance: &[],
                keywords: Keywords::NONE,
                countdown: None,
                rewrites: &[],
                has_spellboost: false,
                faith: None,
                faith_link,
            },
            Parsed {
                abilities,
                enhance: &[],
                keywords: Keywords::NONE,
                countdown: None,
                rewrites: &[],
                has_spellboost: false,
                faith: None,
                faith_text_unread: false,
                incomplete: false,
            },
        )
    }

    fn check_faith_link(faith_link: Option<CardId>, scripted: bool) -> Check {
        let abilities = if scripted {
            vec![faith_reading_ability()]
        } else {
            Vec::new()
        };
        check_abilities(faith_link, &abilities)
    }

    #[test]
    fn a_card_linked_to_another_faith_must_use_it() {
        let check = check_faith_link(Some(CardId::new(7_000_002)), true);
        assert!(check.fields.faith_link, "{:?}", check.wrong);
        assert_eq!(check.verdict, Verdict::Exact);
    }

    #[test]
    fn a_card_linked_to_another_faith_without_using_it_is_a_difference() {
        let check = check_abilities(Some(CardId::new(7_000_002)), &[]);
        assert!(!check.fields.faith_link);
        assert_eq!(check.verdict, Verdict::Wrong);
        assert!(
            check.wrong.iter().any(|w| w == "field:faith_link"),
            "{:?}",
            check.wrong
        );
    }

    #[test]
    fn a_nested_faith_payment_counts_as_using_faith() {
        // `PayFaith` が `Seq` と `If` の中にあっても信仰を使うと読む。
        let abilities = vec![Ability::new(
            cardsim_core::Trigger::Spell,
            Effect::Seq(vec![
                Effect::Draw(Value::Const(1)),
                Effect::If(
                    Cond::OwnTurn,
                    Box::new(Effect::PayFaith {
                        cost: 3,
                        then: Box::new(Effect::Heal(EffectTarget::OwnLeader, Value::Const(1))),
                    }),
                ),
            ]),
        )];
        let check = check_abilities(Some(CardId::new(7_000_002)), &abilities);
        assert!(check.fields.faith_link, "{:?}", check.wrong);
    }

    #[test]
    fn a_nested_granted_faith_ability_counts_as_using_faith() {
        // `GrantFaith` が `Seq` と `If` の中にあっても信仰を使うと読む。
        let abilities = vec![
            Ability::new(
                cardsim_core::Trigger::Spell,
                Effect::Seq(vec![
                    Effect::Draw(Value::Const(1)),
                    Effect::If(Cond::OwnTurn, Box::new(Effect::GrantFaith(1))),
                ]),
            ),
            Ability::faith(
                cardsim_core::Trigger::On(
                    Watch::on(Event::Evolved {
                        kind: EvolutionKind::Either,
                        method: EvolutionMethod::Either,
                    })
                    .by(Actor::Ally)
                    .at(Zone::FIELD)
                    .kind(cardsim_core::CardKind::Follower),
                ),
                Effect::Damage(EffectTarget::EnemyLeader, Value::Const(1)),
            ),
        ];
        let check = check_abilities(Some(CardId::new(7_000_002)), &abilities);
        assert!(check.fields.faith_link, "{:?}", check.wrong);
    }

    #[test]
    fn a_card_without_a_faith_must_not_use_one() {
        let check = check_faith_link(None, true);
        assert!(!check.fields.faith_link);
        assert_eq!(check.verdict, Verdict::Wrong);
        assert!(
            check.wrong.iter().any(|w| w == "field:faith_link"),
            "{:?}",
            check.wrong
        );
    }

    #[test]
    fn a_card_with_its_own_faith_does_not_need_a_faith_effect() {
        let id = CardId::new(7_000_001);
        let check = check_faith_link(Some(id), false);
        assert!(check.fields.faith_link, "{:?}", check.wrong);
        assert_eq!(check.verdict, Verdict::Exact);
    }

    #[test]
    fn the_same_count_is_not_a_difference() {
        let result = check(
            &one_ability_that_merges_the_line(),
            &one_ability_that_merges_the_line(),
            false,
        );
        assert_eq!(result.verdict, Verdict::Exact);
        assert!(!result.counts.differ());
    }

    /// 選択の枚数が `If(c, 0, 1)` で、選んだカードにだけ働く段の後ろに `If(c, …)` の段がある能力。
    /// 文面の形は「場のカード1枚を選ぶ。それを破壊。cなら、1枚を選ぶのではなく相手の場のフォロワーすべてを破壊。」。
    fn ability_with_an_emptied_count(cond: Cond) -> Ability {
        Ability {
            trigger: cardsim_core::Trigger::Spell,
            choices: vec![ChoiceSpec {
                filter: ChoiceFilter::BoardCard,
                count: Value::when(cond.clone(), 0, 1),
            }],
            effect: Effect::Seq(vec![
                Effect::Destroy(EffectTarget::Chosen(0)),
                Effect::If(
                    cond,
                    Box::new(Effect::Destroy(EffectTarget::EnemyFollowers)),
                ),
            ]),
            home: cardsim_core::AbilityHome::Card,
        }
    }

    #[test]
    fn a_play_mode_guard_moves_before_the_choice_it_empties() {
        // 【エンハンス_n】の条件はプレイした時点で決まり、解決中に答えが変わらないので、選択を空にする側の段を選択の段の前へ移してよい。
        let cond = Cond::Enhanced(5);
        assert_eq!(
            normalize_ability(ability_with_an_emptied_count(cond.clone())).effect,
            Effect::Seq(vec![
                Effect::If(
                    cond,
                    Box::new(Effect::Destroy(EffectTarget::EnemyFollowers)),
                ),
                Effect::Destroy(EffectTarget::Chosen(0)),
            ])
        );
    }

    #[test]
    fn a_guard_that_the_choice_can_change_is_not_moved() {
        // 自分の場のアミュレットが2枚以上かという条件は、選んだ自分のアミュレットを破壊すると答えが変わる。
        // 判定を破壊の段より前へ移すと結果が変わりうるので移さない。
        let ability = ability_with_an_emptied_count(Cond::OwnAmuletsAtLeast(2));
        assert_eq!(
            normalize_ability(ability.clone()).effect,
            ability.effect,
            "the swap moved a condition that the chosen card can change"
        );
    }

    #[test]
    fn the_attack_life_comparison_reads_the_subject_and_is_not_moved() {
        // 「これの攻撃力が体力より小さいなら」は能力の主の今の攻撃力と体力を読む。
        // 選んだカードにだけ働く段は、その主の値を変えないが、網羅の一覧では true の側に置く。
        let cond = Cond::ThisAtkLessThanLife;
        assert!(cond_reads_chosen_facts(&cond));
        assert!(cond_reads_chosen_facts(&Cond::ThisAtkGreaterThanLife));
        assert!(cond_reads_chosen_facts(&Cond::Not(Box::new(cond.clone()))));
        assert!(!cond_reads_chosen_facts(&Cond::OwnTurn));
        let ability = ability_with_an_emptied_count(cond);
        assert_eq!(
            normalize_ability(ability.clone()).effect,
            ability.effect,
            "the swap moved a condition about the ability's subject"
        );
    }

    #[test]
    fn a_guard_that_reads_the_board_is_not_moved() {
        // 条件が読む事実を、選んだカードにだけ働く段が変えうるなら移さない。
        for cond in [
            Cond::OwnBoardAtLeast(2),
            Cond::OwnFollowerOriginalCostAtLeast(2),
            Cond::OtherCardOfOriginalCostOnBoard(1),
            Cond::HandCountAtLeast(2),
            Cond::HandTopOriginalCostsExceed(2),
            Cond::DiscardedKind(cardsim_core::CardKind::Spell),
            Cond::SubjectCostIn(2),
            Cond::SubjectHasKeyword(Keywords::WARD),
        ] {
            let ability = ability_with_an_emptied_count(cond.clone());
            assert_eq!(
                normalize_ability(ability.clone()).effect,
                ability.effect,
                "the swap moved {cond:?}"
            );
        }
    }

    fn draw() -> Box<Effect> {
        Box::new(Effect::Draw(Value::Const(1)))
    }

    #[test]
    fn the_order_of_a_condition_nest_does_not_matter() {
        let a = Effect::If(
            Cond::OwnTurn,
            Box::new(Effect::If(Cond::SubjectCostIn(2), draw())),
        );
        let b = Effect::If(
            Cond::SubjectCostIn(2),
            Box::new(Effect::If(Cond::OwnTurn, draw())),
        );
        assert_eq!(normalize_effect(a), normalize_effect(b));
    }

    #[test]
    fn a_nest_with_an_else_or_a_step_between_keeps_its_order() {
        // `else` のある形は、外側の条件が偽のときの結果が変わる。
        let with_else = Effect::If(
            Cond::OwnTurn,
            Box::new(Effect::IfElse(Cond::SubjectCostIn(2), draw(), draw())),
        );
        let swapped = Effect::IfElse(
            Cond::SubjectCostIn(2),
            Box::new(Effect::If(Cond::OwnTurn, draw())),
            draw(),
        );
        assert_ne!(normalize_effect(with_else), normalize_effect(swapped));
        // 間に段がある形は、段が条件の答えを変えうる。
        let between = |outer: Cond, inner: Cond| {
            Effect::If(
                outer,
                Box::new(Effect::Seq(vec![
                    Effect::Draw(Value::Const(1)),
                    Effect::If(inner, draw()),
                ])),
            )
        };
        assert_ne!(
            normalize_effect(between(Cond::OwnTurn, Cond::SubjectCostIn(2))),
            normalize_effect(between(Cond::SubjectCostIn(2), Cond::OwnTurn))
        );
    }
}
